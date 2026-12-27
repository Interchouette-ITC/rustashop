//! `SQLx` product media metadata (issue #402).

use rustashop_domain::{NewProductMedia, ProductMedia, UpdateProductMedia};
use serenade_contracts::PersistenceError;
use sqlx::FromRow;

use crate::catalog::SqlxCatalogRepository;

#[derive(Debug, FromRow)]
struct MediaRow {
    id: String,
    product_id: String,
    storage_key: String,
    mime_type: String,
    byte_size: i64,
    alt_text: Option<String>,
    position: i32,
    is_cover: bool,
}

impl MediaRow {
    fn into_media(self) -> ProductMedia {
        ProductMedia {
            id: self.id,
            product_id: self.product_id,
            storage_key: self.storage_key,
            mime_type: self.mime_type,
            byte_size: self.byte_size,
            alt_text: self.alt_text,
            position: self.position,
            is_cover: self.is_cover,
        }
    }
}

fn internal(error: &sqlx::Error) -> PersistenceError {
    PersistenceError::Internal {
        message: error.to_string(),
    }
}

fn map_db_error(error: &sqlx::Error) -> PersistenceError {
    if let Some(db) = error.as_database_error() {
        match db.code().as_deref() {
            Some("22P02") => {
                return PersistenceError::InvalidInput {
                    message: "invalid identifier syntax".to_owned(),
                };
            }
            Some("23503") => {
                return PersistenceError::NotFound {
                    entity: "product",
                    id: String::new(),
                };
            }
            _ => {}
        }
    }
    internal(error)
}

fn not_found(entity: &'static str, id: &str) -> PersistenceError {
    PersistenceError::NotFound {
        entity,
        id: id.to_owned(),
    }
}

fn invalid_reorder() -> PersistenceError {
    PersistenceError::InvalidInput {
        message: "ids must list every image of the product exactly once".to_owned(),
    }
}

impl SqlxCatalogRepository {
    async fn ensure_product_exists(&self, product_id: &str) -> Result<(), PersistenceError> {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM product WHERE id = $1::uuid)",
        )
        .bind(product_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))?;
        if exists {
            Ok(())
        } else {
            Err(not_found("product", product_id))
        }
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
        self.ensure_product_exists(product_id).await?;
        let sql = "SELECT id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover FROM product_media WHERE product_id = $1::uuid  ORDER BY position, created_at, id";
        let rows = sqlx::query_as::<_, MediaRow>(sql)
            .bind(product_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(MediaRow::into_media).collect())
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
        if product_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = "SELECT id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover FROM product_media WHERE product_id::text = ANY($1)  ORDER BY product_id, position, created_at, id";
        let rows = sqlx::query_as::<_, MediaRow>(sql)
            .bind(product_ids)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(rows.into_iter().map(MediaRow::into_media).collect())
    }

    /// Loads one image by id.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn find_media(
        &self,
        media_id: &str,
    ) -> Result<Option<ProductMedia>, PersistenceError> {
        let sql = "SELECT id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover FROM product_media WHERE id = $1::uuid";
        let row = sqlx::query_as::<_, MediaRow>(sql)
            .bind(media_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| map_db_error(&error))?;
        Ok(row.map(MediaRow::into_media))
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let locked = sqlx::query_scalar::<_, String>(
            "SELECT id::text FROM product WHERE id = $1::uuid FOR UPDATE",
        )
        .bind(&input.product_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        if locked.is_none() {
            return Err(not_found("product", &input.product_id));
        }
        let (count, next_position) = sqlx::query_as::<_, (i64, i32)>(
            "SELECT COUNT(*), COALESCE(MAX(position) + 1, 0) FROM product_media \
             WHERE product_id = $1::uuid",
        )
        .bind(&input.product_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        let cover = count == 0 || input.is_cover;
        if cover && count > 0 {
            sqlx::query("UPDATE product_media SET is_cover = FALSE WHERE product_id = $1::uuid")
                .bind(&input.product_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| map_db_error(&error))?;
        }
        let sql = "INSERT INTO product_media  (id, product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover)  VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7, $8) RETURNING id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover";
        let row = sqlx::query_as::<_, MediaRow>(sql)
            .bind(media_id)
            .bind(&input.product_id)
            .bind(&input.storage_key)
            .bind(&input.mime_type)
            .bind(input.byte_size)
            .bind(input.alt_text.as_deref())
            .bind(next_position)
            .bind(cover)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(row.into_media())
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let sql = "SELECT id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover FROM product_media  WHERE id = $1::uuid AND product_id = $2::uuid FOR UPDATE";
        let current = sqlx::query_as::<_, MediaRow>(sql)
            .bind(media_id)
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?
            .ok_or_else(|| not_found("product_media", media_id))?;
        if let Some(alt) = update.alt_text.as_ref() {
            sqlx::query(
                "UPDATE product_media SET alt_text = $2, updated_at = NOW() WHERE id = $1::uuid",
            )
            .bind(media_id)
            .bind(alt.as_deref())
            .execute(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        }
        if update.is_cover == Some(true) && !current.is_cover {
            sqlx::query("UPDATE product_media SET is_cover = FALSE WHERE product_id = $1::uuid")
                .bind(product_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| map_db_error(&error))?;
            sqlx::query(
                "UPDATE product_media SET is_cover = TRUE, updated_at = NOW() WHERE id = $1::uuid",
            )
            .bind(media_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        }
        let sql = "SELECT id::text AS id, product_id::text AS product_id, storage_key, mime_type, byte_size, alt_text, position, is_cover FROM product_media WHERE id = $1::uuid";
        let row = sqlx::query_as::<_, MediaRow>(sql)
            .bind(media_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(row.into_media())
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
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let deleted = sqlx::query_as::<_, (String, bool)>(
            "DELETE FROM product_media WHERE id = $1::uuid AND product_id = $2::uuid \
             RETURNING storage_key, is_cover",
        )
        .bind(media_id)
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?
        .ok_or_else(|| not_found("product_media", media_id))?;
        if deleted.1 {
            sqlx::query(
                "UPDATE product_media SET is_cover = TRUE WHERE id = (\
                   SELECT id FROM product_media WHERE product_id = $1::uuid \
                   ORDER BY position, created_at, id LIMIT 1)",
            )
            .bind(product_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
        }
        tx.commit().await.map_err(|error| internal(&error))?;
        Ok(deleted.0)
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
        self.ensure_product_exists(product_id).await?;
        let mut tx = self.pool.begin().await.map_err(|error| internal(&error))?;
        let existing = sqlx::query_scalar::<_, String>(
            "SELECT id::text FROM product_media WHERE product_id = $1::uuid FOR UPDATE",
        )
        .bind(product_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| map_db_error(&error))?;
        let mut sorted_existing = existing.clone();
        sorted_existing.sort();
        let mut sorted_ids = ids.to_vec();
        sorted_ids.sort();
        if sorted_existing != sorted_ids {
            return Err(invalid_reorder());
        }
        for (index, id) in ids.iter().enumerate() {
            sqlx::query(
                "UPDATE product_media SET position = $2, updated_at = NOW() WHERE id = $1::uuid",
            )
            .bind(id)
            .bind(i32::try_from(index).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(|error| map_db_error(&error))?;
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
        sqlx::query_scalar::<_, String>(
            "SELECT storage_key FROM product_media WHERE product_id = $1::uuid",
        )
        .bind(product_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| map_db_error(&error))
    }
}

impl SqlxCatalogRepository {
    /// Generates a new UUID for a media row before writing its file.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`] on query failure.
    pub async fn new_media_id(&self) -> Result<String, PersistenceError> {
        sqlx::query_scalar::<_, String>("SELECT gen_random_uuid()::text")
            .fetch_one(&self.pool)
            .await
            .map_err(|error| internal(&error))
    }
}
