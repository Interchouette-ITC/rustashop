//! `SeaORM` product media metadata (issue #402).

use rustashop_domain::{NewProductMedia, ProductMedia, UpdateProductMedia};
use sea_orm::entity::prelude::*;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QueryOrder,
    Set, TransactionTrait,
};
use serenade_contracts::PersistenceError;
use uuid::Uuid;

use crate::catalog::SeaOrmCatalogRepository;
use crate::entities::{product, product_media};

fn into_media(model: product_media::Model) -> ProductMedia {
    ProductMedia {
        id: model.id.to_string(),
        product_id: model.product_id.to_string(),
        storage_key: model.storage_key,
        mime_type: model.mime_type,
        byte_size: model.byte_size,
        alt_text: model.alt_text,
        position: model.position,
        is_cover: model.is_cover,
    }
}

fn internal(error: &DbErr) -> PersistenceError {
    PersistenceError::Internal {
        message: error.to_string(),
    }
}

fn map_db_error(error: &DbErr) -> PersistenceError {
    let text = error.to_string();
    if text.contains("22P02") || text.contains("invalid input syntax for type uuid") {
        return PersistenceError::InvalidInput {
            message: "invalid identifier syntax".to_owned(),
        };
    }
    internal(error)
}

fn parse_uuid(id: &str) -> Result<Uuid, PersistenceError> {
    Uuid::parse_str(id).map_err(|_| PersistenceError::InvalidInput {
        message: "invalid identifier syntax".to_owned(),
    })
}

fn not_found(entity: &'static str, id: &str) -> PersistenceError {
    PersistenceError::NotFound {
        entity,
        id: id.to_owned(),
    }
}

fn ordered() -> sea_orm::Select<product_media::Entity> {
    product_media::Entity::find()
        .order_by_asc(product_media::Column::Position)
        .order_by_asc(product_media::Column::CreatedAt)
        .order_by_asc(product_media::Column::Id)
}

impl SeaOrmCatalogRepository {
    async fn ensure_product_exists(&self, product_id: &str) -> Result<Uuid, PersistenceError> {
        let uuid = parse_uuid(product_id)?;
        let found = product::Entity::find_by_id(uuid)
            .one(&self.db)
            .await
            .map_err(|error| map_db_error(&error))?;
        found.map(|_| uuid).ok_or_else(|| not_found("product", product_id))
    }

    /// Lists images of one product ordered by position.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the product does not exist.
    pub async fn list_product_media(
        &self,
        product_id: &str,
    ) -> Result<Vec<ProductMedia>, PersistenceError> {
        let uuid = self.ensure_product_exists(product_id).await?;
        let rows = ordered()
            .filter(product_media::Column::ProductId.eq(uuid))
            .all(&self.db)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(into_media).collect())
    }

    /// Lists images of several products (unknown ids are ignored).
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_media_for_products(
        &self,
        product_ids: &[String],
    ) -> Result<Vec<ProductMedia>, PersistenceError> {
        let mut uuids = Vec::with_capacity(product_ids.len());
        for id in product_ids {
            if let Ok(uuid) = Uuid::parse_str(id) {
                uuids.push(uuid);
            }
        }
        if uuids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = ordered()
            .filter(product_media::Column::ProductId.is_in(uuids))
            .all(&self.db)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(into_media).collect())
    }

    /// Loads one image by id.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure or invalid id syntax.
    pub async fn find_media(&self, media_id: &str) -> Result<Option<ProductMedia>, PersistenceError> {
        let uuid = parse_uuid(media_id)?;
        let row = product_media::Entity::find_by_id(uuid)
            .one(&self.db)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(row.map(into_media))
    }

    /// Inserts an image row with a caller-generated id, appended at the end.
    ///
    /// The first image of a product becomes its cover.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the product does not exist.
    pub async fn insert_product_media(
        &self,
        media_id: &str,
        input: &NewProductMedia,
    ) -> Result<ProductMedia, PersistenceError> {
        let id = parse_uuid(media_id)?;
        let product_id = parse_uuid(&input.product_id)?;
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let exists = product::Entity::find_by_id(product_id)
            .one(&tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        if exists.is_none() {
            return Err(not_found("product", &input.product_id));
        }
        let current = product_media::Entity::find()
            .filter(product_media::Column::ProductId.eq(product_id))
            .all(&tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        let next_position = current
            .iter()
            .map(|row| row.position)
            .max()
            .map_or(0, |max| max.saturating_add(1));
        let cover = current.is_empty() || input.is_cover;
        if cover && !current.is_empty() {
            product_media::Entity::update_many()
                .col_expr(
                    product_media::Column::IsCover,
                    sea_orm::sea_query::Expr::value(false),
                )
                .filter(product_media::Column::ProductId.eq(product_id))
                .exec(&tx)
                .await
                .map_err(|error| map_db_error(&error))?;
        }
        let now = chrono_now();
        let model = product_media::ActiveModel {
            id: Set(id),
            product_id: Set(product_id),
            storage_key: Set(input.storage_key.clone()),
            mime_type: Set(input.mime_type.clone()),
            byte_size: Set(input.byte_size),
            alt_text: Set(input.alt_text.clone()),
            position: Set(next_position),
            is_cover: Set(cover),
            created_at: Set(now),
            updated_at: Set(now),
        };
        let inserted = model.insert(&tx).await.map_err(|error| map_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(into_media(inserted))
    }

    /// Updates alt text and/or cover flag of one image of a product.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the image does not belong to the product.
    pub async fn update_product_media(
        &self,
        product_id: &str,
        media_id: &str,
        update: &UpdateProductMedia,
    ) -> Result<ProductMedia, PersistenceError> {
        let pid = parse_uuid(product_id)?;
        let mid = parse_uuid(media_id)?;
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let current = product_media::Entity::find_by_id(mid)
            .filter(product_media::Column::ProductId.eq(pid))
            .one(&tx)
            .await
            .map_err(|error| map_db_error(&error))?
            .ok_or_else(|| not_found("product_media", media_id))?;
        if let Some(alt) = update.alt_text.as_ref() {
            let mut active: product_media::ActiveModel = current.clone().into();
            active.alt_text = Set(alt.clone());
            active.updated_at = Set(chrono_now());
            active.update(&tx).await.map_err(|error| map_db_error(&error))?;
        }
        if update.is_cover == Some(true) && !current.is_cover {
            product_media::Entity::update_many()
                .col_expr(
                    product_media::Column::IsCover,
                    sea_orm::sea_query::Expr::value(false),
                )
                .filter(product_media::Column::ProductId.eq(pid))
                .exec(&tx)
                .await
                .map_err(|error| map_db_error(&error))?;
            let fresh = product_media::Entity::find_by_id(mid)
                .one(&tx)
                .await
                .map_err(|error| map_db_error(&error))?
                .ok_or_else(|| not_found("product_media", media_id))?;
            let mut active: product_media::ActiveModel = fresh.into();
            active.is_cover = Set(true);
            active.updated_at = Set(chrono_now());
            active.update(&tx).await.map_err(|error| map_db_error(&error))?;
        }
        let row = product_media::Entity::find_by_id(mid)
            .one(&tx)
            .await
            .map_err(|error| map_db_error(&error))?
            .ok_or_else(|| not_found("product_media", media_id))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(into_media(row))
    }

    /// Deletes one image of a product and returns its storage key.
    ///
    /// When the cover is deleted, the first remaining image becomes the cover.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::NotFound`] when the image does not belong to the product.
    pub async fn delete_product_media(
        &self,
        product_id: &str,
        media_id: &str,
    ) -> Result<String, PersistenceError> {
        let pid = parse_uuid(product_id)?;
        let mid = parse_uuid(media_id)?;
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let current = product_media::Entity::find_by_id(mid)
            .filter(product_media::Column::ProductId.eq(pid))
            .one(&tx)
            .await
            .map_err(|error| map_db_error(&error))?
            .ok_or_else(|| not_found("product_media", media_id))?;
        product_media::Entity::delete_by_id(mid)
            .exec(&tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        if current.is_cover {
            let next = ordered()
                .filter(product_media::Column::ProductId.eq(pid))
                .one(&tx)
                .await
                .map_err(|error| map_db_error(&error))?;
            if let Some(next) = next {
                let mut active: product_media::ActiveModel = next.into();
                active.is_cover = Set(true);
                active.update(&tx).await.map_err(|error| map_db_error(&error))?;
            }
        }
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(current.storage_key)
    }

    /// Reorders all images of a product; `ids` must be a permutation of its image ids.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError::InvalidInput`] when `ids` is not a permutation, or
    /// [`PersistenceError::NotFound`] when the product does not exist.
    pub async fn reorder_product_media(
        &self,
        product_id: &str,
        ids: &[String],
    ) -> Result<Vec<ProductMedia>, PersistenceError> {
        let pid = self.ensure_product_exists(product_id).await?;
        let tx = self.db.begin().await.map_err(|error| internal(&error))?;
        let existing = product_media::Entity::find()
            .filter(product_media::Column::ProductId.eq(pid))
            .all(&tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        let mut sorted_existing: Vec<String> =
            existing.iter().map(|row| row.id.to_string()).collect();
        sorted_existing.sort();
        let mut sorted_ids = ids.to_vec();
        sorted_ids.sort();
        if sorted_existing != sorted_ids {
            return Err(PersistenceError::InvalidInput {
                message: "ids must list every image of the product exactly once".to_owned(),
            });
        }
        for (index, id) in ids.iter().enumerate() {
            let mid = parse_uuid(id)?;
            let row = product_media::Entity::find_by_id(mid)
                .one(&tx)
                .await
                .map_err(|error| map_db_error(&error))?
                .ok_or_else(|| not_found("product_media", id))?;
            let mut active: product_media::ActiveModel = row.into();
            active.position = Set(i32::try_from(index).unwrap_or(i32::MAX));
            active.updated_at = Set(chrono_now());
            active.update(&tx).await.map_err(|error| map_db_error(&error))?;
        }
        tx.commit().await.map_err(|error| internal(&error))?;
        self.list_product_media(product_id).await
    }

    /// Storage keys of all images of a product (to remove files after product deletion).
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn list_product_media_keys(
        &self,
        product_id: &str,
    ) -> Result<Vec<String>, PersistenceError> {
        let Ok(pid) = Uuid::parse_str(product_id) else {
            return Ok(Vec::new());
        };
        let rows = product_media::Entity::find()
            .filter(product_media::Column::ProductId.eq(pid))
            .all(&self.db)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(|row| row.storage_key).collect())
    }
}

fn chrono_now() -> DateTimeWithTimeZone {
    chrono::Utc::now().fixed_offset()
}

#[allow(unused_imports)]
use ConnectionTrait as _;

impl SeaOrmCatalogRepository {
    /// Generates a new UUID for a media row before writing its file.
    ///
    /// # Errors
    ///
    /// Never fails; kept async and fallible to mirror the `SQLx` adapter.
    #[allow(clippy::unused_async)]
    pub async fn new_media_id(&self) -> Result<String, PersistenceError> {
        Ok(Uuid::new_v4().to_string())
    }
}
