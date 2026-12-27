//! `SQLx` catalog repositories (reads and admin CRUD writes).

use rustashop_domain::{
    Category, CategoryRepository, Currency, Money, NewCategory, NewProduct, NewProductVariant,
    Product, ProductRepository, ProductVariant, UpdateCategory, UpdateProduct,
    UpdateProductVariant, UpsertProductVariant, category_slug, normalize_optional_text,
    product_slug, validate_category_name, validate_price, validate_product_name, validate_sku,
    validate_stock,
};
use serenade_contracts::{PageRequest, PersistenceError};
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, Transaction};

/// `SQLx` catalog read and admin write adapter.
#[derive(Clone, Debug)]
pub struct SqlxCatalogRepository {
    pub(crate) pool: PgPool,
}

impl SqlxCatalogRepository {
    /// Creates a repository bound to `pool`.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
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
        let rows = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category ORDER BY slug LIMIT $1 OFFSET $2",
        )
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(CategoryRow::into_category).collect())
    }

    /// Lists all categories (unbounded) ordered by slug for building the public tree.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_category_tree_rows(&self) -> Result<Vec<Category>, PersistenceError> {
        let rows = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category ORDER BY slug, id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(CategoryRow::into_category).collect())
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
        let exists =
            sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM category WHERE slug = $1)")
                .bind(slug)
                .fetch_one(&self.pool)
                .await
                .map_err(|error| map_db_error(&error))?;
        if !exists {
            return Ok(None);
        }
        let rows = sqlx::query_as::<_, ProductRow>(
            "WITH RECURSIVE subtree AS (
                SELECT id FROM category WHERE slug = $1
                UNION
                SELECT c.id FROM category c JOIN subtree s ON c.parent_id = s.id
             )
             SELECT p.id::text AS id, p.category_id::text AS category_id, p.slug, p.name,
                    p.description, p.enabled
             FROM product p
             JOIN subtree s ON p.category_id = s.id
             WHERE p.enabled = TRUE
             ORDER BY p.slug
             LIMIT $2 OFFSET $3",
        )
        .bind(slug)
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        Ok(Some(
            rows.into_iter().map(ProductRow::into_product).collect(),
        ))
    }

    /// Creates a new category.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] when the parent does not exist, the slug conflicts
    /// at the same level, or the query fails.
    pub async fn create_category(&self, input: &NewCategory) -> Result<Category, PersistenceError> {
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        if let Some(parent_id) = input.parent_id.as_deref() {
            ensure_category_exists_tx(&mut tx, parent_id).await?;
        }
        let row = sqlx::query_as::<_, CategoryRow>(
            "INSERT INTO category (parent_id, slug, name)
             VALUES ($1::uuid, $2, $3)
             RETURNING id::text AS id, parent_id::text AS parent_id, slug, name",
        )
        .bind(input.parent_id.as_deref())
        .bind(&input.slug)
        .bind(&input.name)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_catalog_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(row.into_category())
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let all_rows = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category
             WHERE ($1::uuid IS NOT NULL)",
        )
        .bind(category_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        let all: Vec<Category> = all_rows
            .into_iter()
            .map(CategoryRow::into_category)
            .collect();
        let existing = all
            .iter()
            .find(|cat| cat.id == category_id)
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
                    validate_category_parent(&all, category_id, &pid)?;
                    Some(pid)
                }
            },
        };
        let name = match &patch.name {
            None => existing.name,
            Some(raw) => {
                validate_category_name(raw).map_err(|err| invalid_input(&err.to_string()))?
            }
        };
        let slug = match &patch.slug {
            None => existing.slug,
            Some(raw) => category_slug(raw).map_err(|err| invalid_input(&err.to_string()))?,
        };

        let updated = sqlx::query_as::<_, CategoryRow>(
            "UPDATE category
             SET parent_id = $2::uuid, slug = $3, name = $4, updated_at = NOW()
             WHERE id = $1::uuid
             RETURNING id::text AS id, parent_id::text AS parent_id, slug, name",
        )
        .bind(category_id)
        .bind(parent_id.as_deref())
        .bind(&slug)
        .bind(&name)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_catalog_db_error(&error))?
        .into_category();

        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(updated)
    }

    /// Deletes a category. Child categories become roots and products become uncategorized.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing or database errors.
    pub async fn delete_category(&self, category_id: &str) -> Result<(), PersistenceError> {
        let result = sqlx::query("DELETE FROM category WHERE id = $1::uuid")
            .bind(category_id)
            .execute(&self.pool)
            .await
            .map_err(|error| map_db_error(&error))?;
        if result.rows_affected() == 0 {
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
        let rows = sqlx::query_as::<_, ProductRow>(
            "SELECT id::text AS id, category_id::text AS category_id, slug, name, description, enabled
             FROM product ORDER BY slug LIMIT $1 OFFSET $2",
        )
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(ProductRow::into_product).collect())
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
        let rows = sqlx::query_as::<_, VariantRow>(
            "SELECT id::text AS id, product_id::text AS product_id, sku, name,
                    price_minor, currency, stock_quantity
             FROM product_variant
             WHERE product_id = $1::uuid
             ORDER BY sku",
        )
        .bind(product_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;

        rows.into_iter().map(VariantRow::into_variant).collect()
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
        let row = sqlx::query_as::<_, ProductRow>(
            "UPDATE product SET enabled = $2, updated_at = NOW()
             WHERE id = $1::uuid
             RETURNING id::text AS id, category_id::text AS category_id, slug, name, description, enabled",
        )
        .bind(product_id)
        .bind(enabled)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        row.map(ProductRow::into_product)
            .ok_or_else(|| PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            })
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        if let Some(category_id) = input.category_id.as_deref() {
            ensure_category_exists_tx(&mut tx, category_id).await?;
        }
        let product_row = sqlx::query_as::<_, ProductRow>(
            "INSERT INTO product (category_id, slug, name, description, enabled)
             VALUES ($1::uuid, $2, $3, $4, $5)
             RETURNING id::text AS id, category_id::text AS category_id, slug, name, description, enabled",
        )
        .bind(input.category_id.as_deref())
        .bind(&input.slug)
        .bind(&input.name)
        .bind(input.description.as_deref())
        .bind(input.enabled)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_catalog_db_error(&error))?;
        let product = product_row.into_product();

        for variant in &input.variants {
            insert_variant_tx(&mut tx, &product.id, variant).await?;
        }
        let variants = list_variants_tx(&mut tx, &product.id).await?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok((product, variants))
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let existing = sqlx::query_as::<_, ProductRow>(
            "SELECT id::text AS id, category_id::text AS category_id, slug, name, description, enabled
             FROM product WHERE id = $1::uuid FOR UPDATE",
        )
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?
        .ok_or_else(|| PersistenceError::NotFound {
            entity: "product",
            id: product_id.to_owned(),
        })?;

        let category_id = match &patch.category_id {
            None => existing.category_id,
            Some(None) => None,
            Some(Some(raw)) => {
                let normalized = normalize_optional_text(Some(raw.as_str()));
                if let Some(id) = normalized.as_deref() {
                    ensure_category_exists_tx(&mut tx, id).await?;
                }
                normalized
            }
        };
        let slug = match &patch.slug {
            None => existing.slug,
            Some(raw) => product_slug(raw).map_err(|err| invalid_input(&err.to_string()))?,
        };
        let name = match &patch.name {
            None => existing.name,
            Some(raw) => {
                validate_product_name(raw).map_err(|err| invalid_input(&err.to_string()))?
            }
        };
        let description = match &patch.description {
            None => existing.description,
            Some(value) => normalize_optional_text(value.as_deref()),
        };
        let enabled = patch.enabled.unwrap_or(existing.enabled);

        let updated = sqlx::query_as::<_, ProductRow>(
            "UPDATE product
             SET category_id = $2::uuid, slug = $3, name = $4, description = $5,
                 enabled = $6, updated_at = NOW()
             WHERE id = $1::uuid
             RETURNING id::text AS id, category_id::text AS category_id, slug, name, description, enabled",
        )
        .bind(product_id)
        .bind(category_id.as_deref())
        .bind(&slug)
        .bind(&name)
        .bind(description.as_deref())
        .bind(enabled)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_catalog_db_error(&error))?
        .into_product();

        if let Some(entries) = &patch.variants {
            for entry in entries {
                match entry {
                    UpsertProductVariant::Update { id, patch } => {
                        update_variant_tx(&mut tx, &updated.id, id, patch).await?;
                    }
                    UpsertProductVariant::Create(new_variant) => {
                        insert_variant_tx(&mut tx, &updated.id, new_variant).await?;
                    }
                }
            }
        }

        let variants = list_variants_tx(&mut tx, &updated.id).await?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok((updated, variants))
    }

    /// Deletes a product and its variants while keeping existing order line snapshots.
    ///
    /// Removes matching `cart_line` rows from both open and checked-out carts in the
    /// same transaction so customer carts never block admin deletions. Historical
    /// `order_line` snapshots stay intact with `variant_id` set to `NULL`.
    /// Returns the IDs of affected open carts so callers can broadcast updates.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when missing, or DB errors.
    pub async fn delete_product(&self, product_id: &str) -> Result<Vec<String>, PersistenceError> {
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM product WHERE id = $1::uuid)",
        )
        .bind(product_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        if !exists {
            return Err(PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            });
        }

        let affected_open_carts: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT cl.cart_id::text
             FROM cart_line cl
             JOIN cart c ON c.id = cl.cart_id
             JOIN product_variant pv ON pv.id = cl.variant_id
             WHERE pv.product_id = $1::uuid AND c.status = 'open'
             ORDER BY cl.cart_id::text",
        )
        .bind(product_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;

        sqlx::query(
            "DELETE FROM cart_line
             WHERE variant_id IN (SELECT id FROM product_variant WHERE product_id = $1::uuid)",
        )
        .bind(product_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;

        sqlx::query("DELETE FROM product WHERE id = $1::uuid")
            .bind(product_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;

        tx.commit().await.map_err(|error| internal(&error))?;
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM product WHERE id = $1::uuid)",
        )
        .bind(product_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        if !exists {
            return Err(PersistenceError::NotFound {
                entity: "product",
                id: product_id.to_owned(),
            });
        }
        let variant = insert_variant_tx(&mut tx, product_id, input).await?;
        tx.commit().await.map_err(|error| internal(&error))?;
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let variant = update_variant_tx(&mut tx, product_id, variant_id, patch).await?;
        tx.commit().await.map_err(|error| internal(&error))?;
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(
                SELECT 1 FROM product_variant WHERE id = $1::uuid AND product_id = $2::uuid
            )",
        )
        .bind(variant_id)
        .bind(product_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        if !exists {
            return Err(PersistenceError::NotFound {
                entity: "product_variant",
                id: variant_id.to_owned(),
            });
        }

        let affected_open_carts: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT cl.cart_id::text
             FROM cart_line cl
             JOIN cart c ON c.id = cl.cart_id
             WHERE cl.variant_id = $1::uuid AND c.status = 'open'
             ORDER BY cl.cart_id::text",
        )
        .bind(variant_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;

        sqlx::query("DELETE FROM cart_line WHERE variant_id = $1::uuid")
            .bind(variant_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;

        sqlx::query("DELETE FROM product_variant WHERE id = $1::uuid AND product_id = $2::uuid")
            .bind(variant_id)
            .bind(product_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| map_catalog_db_error(&error))?;

        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(affected_open_carts)
    }
}

fn validate_category_parent(
    all: &[Category],
    category_id: &str,
    new_parent_id: &str,
) -> Result<(), PersistenceError> {
    if new_parent_id == category_id {
        return Err(invalid_input("category cannot be its own parent"));
    }
    if !all.iter().any(|cat| cat.id == new_parent_id) {
        return Err(invalid_input(&format!(
            "category `{new_parent_id}` not found"
        )));
    }
    let mut stack = vec![category_id];
    let mut seen = std::collections::HashSet::from([category_id]);
    while let Some(current) = stack.pop() {
        for cat in all {
            if cat.parent_id.as_deref() == Some(current) && seen.insert(cat.id.as_str()) {
                if cat.id == new_parent_id {
                    return Err(invalid_input(
                        "cannot move a category inside its own descendant",
                    ));
                }
                stack.push(cat.id.as_str());
            }
        }
    }
    Ok(())
}

async fn ensure_category_exists_tx(
    tx: &mut Transaction<'_, Postgres>,
    category_id: &str,
) -> Result<(), PersistenceError> {
    let exists =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM category WHERE id = $1::uuid)")
            .bind(category_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(|error| map_db_error(&error))?;
    if !exists {
        return Err(invalid_input(&format!(
            "category `{category_id}` not found"
        )));
    }
    Ok(())
}

async fn list_variants_tx(
    tx: &mut Transaction<'_, Postgres>,
    product_id: &str,
) -> Result<Vec<ProductVariant>, PersistenceError> {
    let rows = sqlx::query_as::<_, VariantRow>(
        "SELECT id::text AS id, product_id::text AS product_id, sku, name,
                price_minor, currency, stock_quantity
         FROM product_variant
         WHERE product_id = $1::uuid
         ORDER BY sku",
    )
    .bind(product_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| map_db_error(&error))?;
    rows.into_iter().map(VariantRow::into_variant).collect()
}

async fn insert_variant_tx(
    tx: &mut Transaction<'_, Postgres>,
    product_id: &str,
    input: &NewProductVariant,
) -> Result<ProductVariant, PersistenceError> {
    let sku = validate_sku(&input.sku).map_err(|err| invalid_input(&err.to_string()))?;
    let name = normalize_optional_text(input.name.as_deref());
    let price = validate_price(input.price.amount_minor, input.price.currency.as_str())
        .map_err(|err| invalid_input(&err.to_string()))?;
    validate_stock(input.stock_quantity).map_err(|err| invalid_input(&err.to_string()))?;

    let row = sqlx::query_as::<_, VariantRow>(
        "INSERT INTO product_variant (product_id, sku, name, price_minor, currency, stock_quantity)
         VALUES ($1::uuid, $2, $3, $4, $5, $6)
         RETURNING id::text AS id, product_id::text AS product_id, sku, name,
                   price_minor, currency, stock_quantity",
    )
    .bind(product_id)
    .bind(sku)
    .bind(name.as_deref())
    .bind(price.amount_minor)
    .bind(price.currency.as_str())
    .bind(input.stock_quantity)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| map_catalog_db_error(&error))?;
    row.into_variant()
}

async fn update_variant_tx(
    tx: &mut Transaction<'_, Postgres>,
    product_id: &str,
    variant_id: &str,
    patch: &UpdateProductVariant,
) -> Result<ProductVariant, PersistenceError> {
    let existing = sqlx::query_as::<_, VariantRow>(
        "SELECT id::text AS id, product_id::text AS product_id, sku, name,
                price_minor, currency, stock_quantity
         FROM product_variant
         WHERE id = $1::uuid AND product_id = $2::uuid
         FOR UPDATE",
    )
    .bind(variant_id)
    .bind(product_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| map_db_error(&error))?
    .ok_or_else(|| PersistenceError::NotFound {
        entity: "product_variant",
        id: variant_id.to_owned(),
    })?;

    let sku = match &patch.sku {
        None => existing.sku,
        Some(raw) => validate_sku(raw).map_err(|err| invalid_input(&err.to_string()))?,
    };
    let name = match &patch.name {
        None => existing.name,
        Some(value) => normalize_optional_text(value.as_deref()),
    };
    let price_minor = patch.price_minor.unwrap_or(existing.price_minor);
    let currency_code = match &patch.currency {
        Some(currency) => currency.as_str().to_owned(),
        None => existing.currency,
    };
    let price = validate_price(price_minor, &currency_code)
        .map_err(|err| invalid_input(&err.to_string()))?;
    let stock_quantity = validate_stock(patch.stock_quantity.unwrap_or(existing.stock_quantity))
        .map_err(|err| invalid_input(&err.to_string()))?;

    let row = sqlx::query_as::<_, VariantRow>(
        "UPDATE product_variant
         SET sku = $3, name = $4, price_minor = $5, currency = $6,
             stock_quantity = $7, updated_at = NOW()
         WHERE id = $1::uuid AND product_id = $2::uuid
         RETURNING id::text AS id, product_id::text AS product_id, sku, name,
                   price_minor, currency, stock_quantity",
    )
    .bind(variant_id)
    .bind(product_id)
    .bind(sku)
    .bind(name.as_deref())
    .bind(price.amount_minor)
    .bind(price.currency.as_str())
    .bind(stock_quantity)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| map_catalog_db_error(&error))?;
    row.into_variant()
}

#[derive(Debug, FromRow)]
struct ProductRow {
    id: String,
    category_id: Option<String>,
    slug: String,
    name: String,
    description: Option<String>,
    enabled: bool,
}

#[derive(Debug, FromRow)]
struct CategoryRow {
    id: String,
    parent_id: Option<String>,
    slug: String,
    name: String,
}

#[derive(Debug, FromRow)]
struct VariantRow {
    id: String,
    product_id: String,
    sku: String,
    name: Option<String>,
    price_minor: i64,
    currency: String,
    stock_quantity: i32,
}

impl ProductRow {
    fn into_product(self) -> Product {
        Product {
            id: self.id,
            category_id: self.category_id,
            slug: self.slug,
            name: self.name,
            description: self.description,
            enabled: self.enabled,
        }
    }
}

impl CategoryRow {
    fn into_category(self) -> Category {
        Category {
            id: self.id,
            parent_id: self.parent_id,
            slug: self.slug,
            name: self.name,
        }
    }
}

impl VariantRow {
    fn into_variant(self) -> Result<ProductVariant, PersistenceError> {
        let currency =
            Currency::new(&self.currency).map_err(|error| PersistenceError::Internal {
                message: error.to_string(),
            })?;
        Ok(ProductVariant {
            id: self.id,
            product_id: self.product_id,
            sku: self.sku,
            name: self.name,
            price: Money::new(self.price_minor, currency),
            stock_quantity: self.stock_quantity,
        })
    }
}

fn invalid_input(message: &str) -> PersistenceError {
    PersistenceError::InvalidInput {
        message: message.to_owned(),
    }
}

fn internal(error: &sqlx::Error) -> PersistenceError {
    PersistenceError::Internal {
        message: error.to_string(),
    }
}

fn map_db_error(error: &sqlx::Error) -> PersistenceError {
    if let Some(db) = error.as_database_error()
        && db.code().as_deref() == Some("22P02")
    {
        return invalid_input("invalid identifier syntax");
    }
    internal(error)
}

fn map_catalog_db_error(error: &sqlx::Error) -> PersistenceError {
    if let Some(db) = error.as_database_error() {
        match db.code().as_deref() {
            Some("23505") => {
                let constraint = match db.constraint() {
                    Some("product_slug_key") => "product_slug",
                    Some("product_variant_sku_key") => "product_variant_sku",
                    Some("category_slug_parent_unique" | "category_root_slug_idx") => {
                        "category_slug"
                    }
                    _ => "catalog_unique",
                };
                return PersistenceError::Conflict { constraint };
            }
            Some("23503") => {
                return PersistenceError::Conflict {
                    constraint: "catalog_foreign_key",
                };
            }
            Some("22P02" | "23514") => {
                return invalid_input(db.message());
            }
            _ => {}
        }
    }
    internal(error)
}

impl ProductRepository for SqlxCatalogRepository {
    type Error = PersistenceError;
    type Id = String;
    type Product = Product;

    async fn find_by_id(&self, id: &Self::Id) -> Result<Option<Self::Product>, Self::Error> {
        let row = sqlx::query_as::<_, ProductRow>(
            "SELECT id::text AS id, category_id::text AS category_id, slug, name, description, enabled
             FROM product WHERE id = $1::uuid",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(row.map(ProductRow::into_product))
    }

    async fn find_by_slug(&self, slug: &str) -> Result<Option<Self::Product>, Self::Error> {
        let Ok(slug) = product_slug(slug) else {
            return Ok(None);
        };
        let row = sqlx::query_as::<_, ProductRow>(
            "SELECT id::text AS id, category_id::text AS category_id, slug, name, description, enabled
             FROM product WHERE slug = $1",
        )
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(row.map(ProductRow::into_product))
    }

    async fn list(&self, page: PageRequest) -> Result<Vec<Self::Product>, Self::Error> {
        let rows = sqlx::query_as::<_, ProductRow>(
            "SELECT id::text AS id, category_id::text AS category_id, slug, name, description, enabled
             FROM product WHERE enabled = TRUE ORDER BY slug LIMIT $1 OFFSET $2",
        )
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(ProductRow::into_product).collect())
    }
}

impl CategoryRepository for SqlxCatalogRepository {
    type Error = PersistenceError;
    type Id = String;
    type Category = Category;

    async fn find_by_id(&self, id: &Self::Id) -> Result<Option<Self::Category>, Self::Error> {
        let row = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category WHERE id = $1::uuid",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(row.map(CategoryRow::into_category))
    }

    async fn find_by_slug(
        &self,
        slug: &str,
        parent_id: Option<&Self::Id>,
    ) -> Result<Option<Self::Category>, Self::Error> {
        let row = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category
             WHERE slug = $1 AND parent_id IS NOT DISTINCT FROM $2::uuid",
        )
        .bind(slug)
        .bind(parent_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(row.map(CategoryRow::into_category))
    }

    async fn list_children(
        &self,
        parent_id: Option<&Self::Id>,
        page: PageRequest,
    ) -> Result<Vec<Self::Category>, Self::Error> {
        let rows = sqlx::query_as::<_, CategoryRow>(
            "SELECT id::text AS id, parent_id::text AS parent_id, slug, name
             FROM category
             WHERE parent_id IS NOT DISTINCT FROM $1::uuid
             ORDER BY slug LIMIT $2 OFFSET $3",
        )
        .bind(parent_id)
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| internal(&error))?;
        Ok(rows.into_iter().map(CategoryRow::into_category).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustashop_domain::{CategoryRepository, ProductRepository};

    fn assert_product_repo<T: ProductRepository>() {}
    fn assert_category_repo<T: CategoryRepository>() {}

    #[test]
    fn sqlx_catalog_implements_repository_traits() {
        assert_product_repo::<SqlxCatalogRepository>();
        assert_category_repo::<SqlxCatalogRepository>();
    }
}

#[cfg(test)]
mod catalog_error_unit_tests {
    use super::*;

    #[test]
    fn map_catalog_db_error_falls_back_to_internal_for_non_db_errors() {
        let err = sqlx::Error::Protocol("boom".into());
        assert!(matches!(
            map_catalog_db_error(&err),
            PersistenceError::Internal { .. }
        ));
    }
}
