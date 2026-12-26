//! `SeaORM` catalog repositories (reads and admin CRUD writes).

use rustashop_domain::{
    Category, CategoryRepository, Currency, Money, NewCategory, NewProduct, NewProductVariant,
    Product, ProductRepository, ProductVariant, UpdateCategory, UpdateProduct,
    UpdateProductVariant, UpsertProductVariant, category_slug, normalize_optional_text,
    product_slug, validate_category_name, validate_price, validate_product_name, validate_sku,
    validate_stock,
};
use sea_orm::entity::prelude::*;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, TransactionTrait,
};
use serenade_contracts::{PageRequest, PersistenceError};
use uuid::Uuid;

use crate::entities::{cart, cart_line, category, product, product_variant};

/// `SeaORM` catalog read and admin write adapter.
#[derive(Clone, Debug)]
pub struct SeaOrmCatalogRepository {
    pub(crate) db: DatabaseConnection,
}

impl SeaOrmCatalogRepository {
    /// Creates a repository bound to `db`.
    #[must_use]
    pub const fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Lists all categories ordered by slug.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_all_categories(
        &self,
        page: PageRequest,
    ) -> Result<Vec<Category>, PersistenceError> {
        let rows = category::Entity::find()
            .order_by_asc(category::Column::Slug)
            .limit(u64::from(page.limit))
            .offset(u64::from(page.offset))
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(category_from_model).collect())
    }

    /// Lists all categories (unbounded) ordered by slug for building the public tree.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_category_tree_rows(&self) -> Result<Vec<Category>, PersistenceError> {
        let rows = category::Entity::find()
            .order_by_asc(category::Column::Slug)
            .order_by_asc(category::Column::Id)
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(category_from_model).collect())
    }

    /// Lists enabled products belonging to the category matching `slug` or any descendant.
    ///
    /// Returns `Ok(None)` when no category with `slug` exists.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_enabled_products_by_category_slug(
        &self,
        slug: &str,
        page: PageRequest,
    ) -> Result<Option<Vec<Product>>, PersistenceError> {
        let all = category::Entity::find()
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        let roots: Vec<Uuid> = all
            .iter()
            .filter(|cat| cat.slug == slug)
            .map(|cat| cat.id)
            .collect();
        if roots.is_empty() {
            return Ok(None);
        }
        let subtree = collect_descendant_ids(&all, &roots);
        let rows = product::Entity::find()
            .filter(product::Column::Enabled.eq(true))
            .filter(product::Column::CategoryId.is_in(subtree))
            .order_by_asc(product::Column::Slug)
            .limit(u64::from(page.limit))
            .offset(u64::from(page.offset))
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(Some(rows.into_iter().map(product_from_model).collect()))
    }

    /// Creates a new category.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] when the parent does not exist, the slug conflicts
    /// at the same level, or the query fails.
    pub async fn create_category(&self, input: &NewCategory) -> Result<Category, PersistenceError> {
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let parent_uuid = match input.parent_id.as_deref() {
            Some(id) => Some(ensure_category_exists_conn(&tx, id).await?),
            None => None,
        };
        let now = chrono::Utc::now().into();
        let model = category::ActiveModel {
            id: Set(Uuid::new_v4()),
            parent_id: Set(parent_uuid),
            slug: Set(input.slug.clone()),
            name: Set(input.name.clone()),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(&tx)
        .await
        .map_err(|error| map_catalog_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(category_from_model(model))
    }

    /// Updates a category (rename, slug change, or reparent/move).
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing, [`PersistenceError::InvalidInput`]
    /// on invalid parent or cycle, [`PersistenceError::Conflict`] on duplicate slug at level,
    /// or [`PersistenceError::Internal`] on database failure.
    pub async fn update_category(
        &self,
        category_id: &str,
        patch: &UpdateCategory,
    ) -> Result<Category, PersistenceError> {
        let uuid = parse_uuid(category_id)?;
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let all = category::Entity::find()
            .all(&tx)
            .await
            .map_err(|error| internal(&error))?;
        let existing = all
            .iter()
            .find(|cat| cat.id == uuid)
            .cloned()
            .ok_or_else(|| PersistenceError::NotFound {
                entity: "category",
                id: category_id.to_owned(),
            })?;

        let parent_id = match &patch.parent_id {
            None => existing.parent_id,
            Some(None) => None,
            Some(Some(raw)) => match normalize_optional_text(Some(raw.as_str())) {
                None => None,
                Some(pid) => {
                    let parent_uuid = parse_uuid(&pid)?;
                    if parent_uuid == uuid {
                        return Err(invalid_input("category cannot be its own parent"));
                    }
                    if !all.iter().any(|cat| cat.id == parent_uuid) {
                        return Err(invalid_input(&format!("category `{pid}` not found")));
                    }
                    let descendants = collect_descendant_ids(&all, &[uuid]);
                    if descendants.contains(&parent_uuid) {
                        return Err(invalid_input(
                            "cannot move a category inside its own descendant",
                        ));
                    }
                    Some(parent_uuid)
                }
            },
        };
        let name = match &patch.name {
            None => existing.name.clone(),
            Some(raw) => {
                validate_category_name(raw).map_err(|err| invalid_input(&err.to_string()))?
            }
        };
        let slug = match &patch.slug {
            None => existing.slug.clone(),
            Some(raw) => category_slug(raw).map_err(|err| invalid_input(&err.to_string()))?,
        };

        let mut active: category::ActiveModel = existing.into();
        active.parent_id = Set(parent_id);
        active.slug = Set(slug);
        active.name = Set(name);
        active.updated_at = Set(chrono::Utc::now().into());
        let updated = active
            .update(&tx)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(category_from_model(updated))
    }

    /// Deletes a category. Child categories become roots and products become uncategorized.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing or database errors.
    pub async fn delete_category(&self, category_id: &str) -> Result<(), PersistenceError> {
        let uuid = parse_uuid(category_id)?;
        let deleted = category::Entity::delete_by_id(uuid)
            .exec(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        if deleted.rows_affected == 0 {
            return Err(PersistenceError::NotFound {
                entity: "category",
                id: category_id.to_owned(),
            });
        }
        Ok(())
    }

    /// Lists all products for admin (includes disabled), slug order.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_all_products(
        &self,
        page: PageRequest,
    ) -> Result<Vec<Product>, PersistenceError> {
        let rows = product::Entity::find()
            .order_by_asc(product::Column::Slug)
            .limit(u64::from(page.limit))
            .offset(u64::from(page.offset))
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(product_from_model).collect())
    }

    /// Lists purchasable variants for a product (SKU order).
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_variants_for_product(
        &self,
        product_id: &str,
    ) -> Result<Vec<ProductVariant>, PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        list_variants_conn(&self.db, uuid).await
    }

    /// Updates `enabled` for a product (admin write) and returns the row.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] when the id is invalid, missing, or the query fails.
    pub async fn set_product_enabled(
        &self,
        product_id: &str,
        enabled: bool,
    ) -> Result<Product, PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        let model = product::Entity::find_by_id(uuid)
            .one(&self.db)
            .await
            .map_err(|error| internal(&error))?
            .ok_or_else(|| PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            })?;
        let mut active: product::ActiveModel = model.into();
        active.enabled = Set(enabled);
        active.updated_at = Set(chrono::Utc::now().into());
        let updated = active
            .update(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(product_from_model(updated))
    }

    /// Creates a product with at least one variant in a single transaction.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::InvalidInput`] on invalid fields or unknown category,
    /// [`PersistenceError::Conflict`] on duplicate slug or SKU, or internal errors.
    pub async fn create_product(
        &self,
        input: &NewProduct,
    ) -> Result<(Product, Vec<ProductVariant>), PersistenceError> {
        if input.variants.is_empty() {
            return Err(invalid_input("product must have at least one variant"));
        }
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let category_uuid = match input.category_id.as_deref() {
            Some(id) => Some(ensure_category_exists_conn(&txn, id).await?),
            None => None,
        };
        let now: DateTimeWithTimeZone = chrono::Utc::now().into();
        let active = product::ActiveModel {
            id: Set(Uuid::new_v4()),
            category_id: Set(category_uuid),
            slug: Set(input.slug.clone()),
            name: Set(input.name.clone()),
            description: Set(input.description.clone()),
            enabled: Set(input.enabled),
            created_at: Set(now),
            updated_at: Set(now),
        };
        let inserted = active
            .insert(&txn)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;
        for variant in &input.variants {
            insert_variant_conn(&txn, inserted.id, variant).await?;
        }
        let variants = list_variants_conn(&txn, inserted.id).await?;
        txn.commit().await.map_err(|error| internal(&error))?;
        Ok((product_from_model(inserted), variants))
    }

    /// Updates a product and optionally upserts variants inside one transaction.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the product or a referenced variant
    /// is missing, [`PersistenceError::Conflict`] on duplicate slug or SKU, or
    /// [`PersistenceError::InvalidInput`] on invalid fields.
    pub async fn update_product(
        &self,
        product_id: &str,
        patch: &UpdateProduct,
    ) -> Result<(Product, Vec<ProductVariant>), PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let existing = product::Entity::find_by_id(uuid)
            .one(&txn)
            .await
            .map_err(|error| internal(&error))?
            .ok_or_else(|| PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            })?;

        let category_id = match &patch.category_id {
            None => existing.category_id,
            Some(None) => None,
            Some(Some(raw)) => match normalize_optional_text(Some(raw.as_str())) {
                Some(id) => Some(ensure_category_exists_conn(&txn, &id).await?),
                None => None,
            },
        };
        let slug = match &patch.slug {
            None => existing.slug.clone(),
            Some(raw) => product_slug(raw).map_err(|err| invalid_input(&err.to_string()))?,
        };
        let name = match &patch.name {
            None => existing.name.clone(),
            Some(raw) => {
                validate_product_name(raw).map_err(|err| invalid_input(&err.to_string()))?
            }
        };
        let description = match &patch.description {
            None => existing.description.clone(),
            Some(value) => normalize_optional_text(value.as_deref()),
        };
        let enabled = patch.enabled.unwrap_or(existing.enabled);

        let mut active: product::ActiveModel = existing.into();
        active.category_id = Set(category_id);
        active.slug = Set(slug);
        active.name = Set(name);
        active.description = Set(description);
        active.enabled = Set(enabled);
        active.updated_at = Set(chrono::Utc::now().into());
        let updated = active
            .update(&txn)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;

        if let Some(entries) = &patch.variants {
            for entry in entries {
                match entry {
                    UpsertProductVariant::Update { id, patch } => {
                        let variant_uuid = parse_uuid(id)?;
                        update_variant_conn(&txn, updated.id, variant_uuid, id, patch).await?;
                    }
                    UpsertProductVariant::Create(new_variant) => {
                        insert_variant_conn(&txn, updated.id, new_variant).await?;
                    }
                }
            }
        }

        let variants = list_variants_conn(&txn, updated.id).await?;
        txn.commit().await.map_err(|error| internal(&error))?;
        Ok((product_from_model(updated), variants))
    }

    /// Deletes a product and its variants while keeping existing order line snapshots.
    ///
    /// Removes matching `cart_line` rows from both open and checked-out carts in the
    /// same transaction so customer carts never block admin deletions.
    /// Returns the IDs of affected open carts so callers can broadcast updates.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing, or DB errors.
    pub async fn delete_product(&self, product_id: &str) -> Result<Vec<String>, PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let exists = product::Entity::find_by_id(uuid)
            .one(&txn)
            .await
            .map_err(|error| internal(&error))?;
        if exists.is_none() {
            return Err(PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            });
        }

        let variant_ids: Vec<Uuid> = product_variant::Entity::find()
            .filter(product_variant::Column::ProductId.eq(uuid))
            .all(&txn)
            .await
            .map_err(|error| internal(&error))?
            .into_iter()
            .map(|row| row.id)
            .collect();
        let affected_open_carts = cleanup_cart_lines_for_variants(&txn, &variant_ids).await?;

        product::Entity::delete_by_id(uuid)
            .exec(&txn)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;

        txn.commit().await.map_err(|error| internal(&error))?;
        Ok(affected_open_carts)
    }

    /// Creates a new variant attached to `product_id`.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the product does not exist,
    /// [`PersistenceError::Conflict`] on duplicate SKU, or validation/DB errors.
    pub async fn create_variant(
        &self,
        product_id: &str,
        input: &NewProductVariant,
    ) -> Result<ProductVariant, PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let exists = product::Entity::find_by_id(uuid)
            .one(&txn)
            .await
            .map_err(|error| internal(&error))?;
        if exists.is_none() {
            return Err(PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            });
        }
        let variant = insert_variant_conn(&txn, uuid, input).await?;
        txn.commit().await.map_err(|error| internal(&error))?;
        Ok(variant)
    }

    /// Updates a variant belonging to `product_id`.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the variant is missing on the
    /// product, [`PersistenceError::Conflict`] on duplicate SKU, or validation/DB errors.
    pub async fn update_variant(
        &self,
        product_id: &str,
        variant_id: &str,
        patch: &UpdateProductVariant,
    ) -> Result<ProductVariant, PersistenceError> {
        let product_uuid = parse_uuid(product_id)?;
        let variant_uuid = parse_uuid(variant_id)?;
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let variant =
            update_variant_conn(&txn, product_uuid, variant_uuid, variant_id, patch).await?;
        txn.commit().await.map_err(|error| internal(&error))?;
        Ok(variant)
    }

    /// Deletes a variant belonging to `product_id` while preserving order line snapshots.
    ///
    /// Removes matching `cart_line` rows from both open and checked-out carts in the
    /// same transaction so customer carts never block admin deletions.
    /// Returns the IDs of affected open carts so callers can broadcast updates.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing, or DB errors.
    pub async fn delete_variant(
        &self,
        product_id: &str,
        variant_id: &str,
    ) -> Result<Vec<String>, PersistenceError> {
        let product_uuid = parse_uuid(product_id)?;
        let variant_uuid = parse_uuid(variant_id)?;
        let txn = self.db.begin().await.map_err(|error| internal(&error))?;
        let exists = product_variant::Entity::find()
            .filter(product_variant::Column::Id.eq(variant_uuid))
            .filter(product_variant::Column::ProductId.eq(product_uuid))
            .one(&txn)
            .await
            .map_err(|error| internal(&error))?;
        if exists.is_none() {
            return Err(PersistenceError::NotFound {
                entity: "product_variant",
                id: variant_id.to_owned(),
            });
        }
        let affected_open_carts = cleanup_cart_lines_for_variants(&txn, &[variant_uuid]).await?;
        product_variant::Entity::delete_by_id(variant_uuid)
            .exec(&txn)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;
        txn.commit().await.map_err(|error| internal(&error))?;
        Ok(affected_open_carts)
    }
}

fn collect_descendant_ids(all: &[category::Model], roots: &[Uuid]) -> Vec<Uuid> {
    use std::collections::HashSet;
    let mut seen: HashSet<Uuid> = roots.iter().copied().collect();
    let mut stack: Vec<Uuid> = roots.to_vec();
    while let Some(current) = stack.pop() {
        for cat in all {
            if cat.parent_id == Some(current) && seen.insert(cat.id) {
                stack.push(cat.id);
            }
        }
    }
    seen.into_iter().collect()
}

async fn ensure_category_exists_conn<C: ConnectionTrait>(
    db: &C,
    category_id: &str,
) -> Result<Uuid, PersistenceError> {
    let uuid = parse_uuid(category_id)?;
    let exists = category::Entity::find_by_id(uuid)
        .one(db)
        .await
        .map_err(|error| internal(&error))?;
    if exists.is_none() {
        return Err(invalid_input(&format!(
            "category `{category_id}` not found"
        )));
    }
    Ok(uuid)
}

async fn list_variants_conn<C: ConnectionTrait>(
    db: &C,
    product_uuid: Uuid,
) -> Result<Vec<ProductVariant>, PersistenceError> {
    let rows = product_variant::Entity::find()
        .filter(product_variant::Column::ProductId.eq(product_uuid))
        .order_by_asc(product_variant::Column::Sku)
        .all(db)
        .await
        .map_err(|error| internal(&error))?;
    rows.into_iter().map(variant_from_model).collect()
}

async fn insert_variant_conn<C: ConnectionTrait>(
    db: &C,
    product_uuid: Uuid,
    input: &NewProductVariant,
) -> Result<ProductVariant, PersistenceError> {
    let sku = validate_sku(&input.sku).map_err(|err| invalid_input(&err.to_string()))?;
    let name = normalize_optional_text(input.name.as_deref());
    let price = validate_price(input.price.amount_minor, input.price.currency.as_str())
        .map_err(|err| invalid_input(&err.to_string()))?;
    validate_stock(input.stock_quantity).map_err(|err| invalid_input(&err.to_string()))?;

    let now: DateTimeWithTimeZone = chrono::Utc::now().into();
    let active = product_variant::ActiveModel {
        id: Set(Uuid::new_v4()),
        product_id: Set(product_uuid),
        sku: Set(sku),
        name: Set(name),
        price_minor: Set(price.amount_minor),
        currency: Set(price.currency.as_str().to_owned()),
        stock_quantity: Set(input.stock_quantity),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let inserted = active
        .insert(db)
        .await
        .map_err(|error| map_catalog_db_error(&error))?;
    variant_from_model(inserted)
}

async fn update_variant_conn<C: ConnectionTrait>(
    db: &C,
    product_uuid: Uuid,
    variant_uuid: Uuid,
    variant_id: &str,
    patch: &UpdateProductVariant,
) -> Result<ProductVariant, PersistenceError> {
    let existing = product_variant::Entity::find()
        .filter(product_variant::Column::Id.eq(variant_uuid))
        .filter(product_variant::Column::ProductId.eq(product_uuid))
        .one(db)
        .await
        .map_err(|error| internal(&error))?
        .ok_or_else(|| PersistenceError::NotFound {
            entity: "product_variant",
            id: variant_id.to_owned(),
        })?;

    let sku = match &patch.sku {
        None => existing.sku.clone(),
        Some(raw) => validate_sku(raw).map_err(|err| invalid_input(&err.to_string()))?,
    };
    let name = match &patch.name {
        None => existing.name.clone(),
        Some(value) => normalize_optional_text(value.as_deref()),
    };
    let price_minor = patch.price_minor.unwrap_or(existing.price_minor);
    let currency_code = match &patch.currency {
        Some(currency) => currency.as_str().to_owned(),
        None => existing.currency.clone(),
    };
    let price = validate_price(price_minor, &currency_code)
        .map_err(|err| invalid_input(&err.to_string()))?;
    let stock_quantity = validate_stock(patch.stock_quantity.unwrap_or(existing.stock_quantity))
        .map_err(|err| invalid_input(&err.to_string()))?;

    let mut active: product_variant::ActiveModel = existing.into();
    active.sku = Set(sku);
    active.name = Set(name);
    active.price_minor = Set(price.amount_minor);
    active.currency = Set(price.currency.as_str().to_owned());
    active.stock_quantity = Set(stock_quantity);
    active.updated_at = Set(chrono::Utc::now().into());
    let updated = active
        .update(db)
        .await
        .map_err(|error| map_catalog_db_error(&error))?;
    variant_from_model(updated)
}

async fn cleanup_cart_lines_for_variants<C: ConnectionTrait>(
    db: &C,
    variant_ids: &[Uuid],
) -> Result<Vec<String>, PersistenceError> {
    if variant_ids.is_empty() {
        return Ok(Vec::new());
    }
    let lines = cart_line::Entity::find()
        .filter(cart_line::Column::VariantId.is_in(variant_ids.iter().copied()))
        .all(db)
        .await
        .map_err(|error| internal(&error))?;
    if lines.is_empty() {
        return Ok(Vec::new());
    }
    let cart_ids: Vec<Uuid> = lines.iter().map(|line| line.cart_id).collect();
    let mut open_cart_ids: Vec<String> = cart::Entity::find()
        .filter(cart::Column::Id.is_in(cart_ids))
        .filter(cart::Column::Status.eq("open"))
        .all(db)
        .await
        .map_err(|error| internal(&error))?
        .into_iter()
        .map(|c| c.id.to_string())
        .collect();
    open_cart_ids.sort();
    open_cart_ids.dedup();
    let line_ids: Vec<Uuid> = lines.into_iter().map(|line| line.id).collect();
    cart_line::Entity::delete_many()
        .filter(cart_line::Column::Id.is_in(line_ids))
        .exec(db)
        .await
        .map_err(|error| internal(&error))?;
    Ok(open_cart_ids)
}

fn invalid_input(message: &str) -> PersistenceError {
    PersistenceError::InvalidInput {
        message: message.to_owned(),
    }
}

fn internal(error: &DbErr) -> PersistenceError {
    PersistenceError::Internal {
        message: error.to_string(),
    }
}

fn map_catalog_db_error(error: &DbErr) -> PersistenceError {
    let text = error.to_string();
    if text.contains("duplicate key") {
        let constraint = if text.contains("product_slug_key") {
            "product_slug"
        } else if text.contains("product_variant_sku_key") {
            "product_variant_sku"
        } else if text.contains("category_slug_parent_unique")
            || text.contains("category_root_slug_idx")
        {
            "category_slug"
        } else {
            "catalog_unique"
        };
        return PersistenceError::Conflict { constraint };
    }
    if text.contains("violates foreign key constraint") {
        return PersistenceError::Conflict {
            constraint: "catalog_foreign_key",
        };
    }
    if text.contains("violates check constraint") {
        return invalid_input(&text);
    }
    internal(error)
}

fn parse_uuid(id: &str) -> Result<Uuid, PersistenceError> {
    Uuid::parse_str(id).map_err(|_| PersistenceError::InvalidInput {
        message: format!("invalid id `{id}`"),
    })
}

fn product_from_model(model: product::Model) -> Product {
    Product {
        id: model.id.to_string(),
        category_id: model.category_id.map(|id| id.to_string()),
        slug: model.slug,
        name: model.name,
        description: model.description,
        enabled: model.enabled,
    }
}

fn category_from_model(model: category::Model) -> Category {
    Category {
        id: model.id.to_string(),
        parent_id: model.parent_id.map(|id| id.to_string()),
        slug: model.slug,
        name: model.name,
    }
}

fn variant_from_model(row: product_variant::Model) -> Result<ProductVariant, PersistenceError> {
    let currency = Currency::new(&row.currency).map_err(|error| PersistenceError::Internal {
        message: error.to_string(),
    })?;
    Ok(ProductVariant {
        id: row.id.to_string(),
        product_id: row.product_id.to_string(),
        sku: row.sku,
        name: row.name,
        price: Money::new(row.price_minor, currency),
        stock_quantity: row.stock_quantity,
    })
}

impl ProductRepository for SeaOrmCatalogRepository {
    type Error = PersistenceError;
    type Id = String;
    type Product = Product;

    async fn find_by_id(&self, id: &Self::Id) -> Result<Option<Self::Product>, Self::Error> {
        let uuid = parse_uuid(id)?;
        let row = product::Entity::find_by_id(uuid)
            .one(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(row.map(product_from_model))
    }

    async fn find_by_slug(&self, slug: &str) -> Result<Option<Self::Product>, Self::Error> {
        let Ok(slug) = product_slug(slug) else {
            return Ok(None);
        };
        let row = product::Entity::find()
            .filter(product::Column::Slug.eq(slug))
            .one(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(row.map(product_from_model))
    }

    async fn list(&self, page: PageRequest) -> Result<Vec<Self::Product>, Self::Error> {
        let rows = product::Entity::find()
            .filter(product::Column::Enabled.eq(true))
            .order_by_asc(product::Column::Slug)
            .limit(u64::from(page.limit))
            .offset(u64::from(page.offset))
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(product_from_model).collect())
    }
}

impl CategoryRepository for SeaOrmCatalogRepository {
    type Error = PersistenceError;
    type Id = String;
    type Category = Category;

    async fn find_by_id(&self, id: &Self::Id) -> Result<Option<Self::Category>, Self::Error> {
        let uuid = parse_uuid(id)?;
        let row = category::Entity::find_by_id(uuid)
            .one(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(row.map(category_from_model))
    }

    async fn find_by_slug(
        &self,
        slug: &str,
        parent_id: Option<&Self::Id>,
    ) -> Result<Option<Self::Category>, Self::Error> {
        let mut query = category::Entity::find().filter(category::Column::Slug.eq(slug));
        query = match parent_id {
            Some(id) => query.filter(category::Column::ParentId.eq(parse_uuid(id)?)),
            None => query.filter(category::Column::ParentId.is_null()),
        };
        let row = query
            .one(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(row.map(category_from_model))
    }

    async fn list_children(
        &self,
        parent_id: Option<&Self::Id>,
        page: PageRequest,
    ) -> Result<Vec<Self::Category>, Self::Error> {
        let mut query = category::Entity::find();
        query = match parent_id {
            Some(id) => query.filter(category::Column::ParentId.eq(parse_uuid(id)?)),
            None => query.filter(category::Column::ParentId.is_null()),
        };
        let rows = query
            .order_by_asc(category::Column::Slug)
            .limit(u64::from(page.limit))
            .offset(u64::from(page.offset))
            .all(&self.db)
            .await
            .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(category_from_model).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustashop_domain::{CategoryRepository, ProductRepository};

    fn assert_product_repo<T: ProductRepository>() {}
    fn assert_category_repo<T: CategoryRepository>() {}

    #[test]
    fn seaorm_catalog_implements_repository_traits() {
        assert_product_repo::<SeaOrmCatalogRepository>();
        assert_category_repo::<SeaOrmCatalogRepository>();
    }
}

#[cfg(test)]
mod catalog_error_unit_tests {
    use super::*;

    #[test]
    fn map_catalog_db_error_covers_all_branches() {
        assert!(matches!(
            map_catalog_db_error(&DbErr::Custom("duplicate key custom_idx".into())),
            PersistenceError::Conflict {
                constraint: "catalog_unique"
            }
        ));
        assert!(matches!(
            map_catalog_db_error(&DbErr::Custom("violates foreign key constraint".into())),
            PersistenceError::Conflict {
                constraint: "catalog_foreign_key"
            }
        ));
        assert!(matches!(
            map_catalog_db_error(&DbErr::Custom("violates check constraint".into())),
            PersistenceError::InvalidInput { .. }
        ));
        assert!(matches!(
            map_catalog_db_error(&DbErr::Custom("other error".into())),
            PersistenceError::Internal { .. }
        ));
    }
}
