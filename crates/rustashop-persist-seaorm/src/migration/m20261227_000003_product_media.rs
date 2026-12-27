//! Product media table (issue #402), mirroring `SQLx` `003_product_media.sql`.

use sea_orm_migration::prelude::*;

/// Embedded SQL shared with the `SQLx` migration path.
pub const PRODUCT_MEDIA_SQL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../rustashop-persist-sqlx/migrations/003_product_media.sql"
));

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(PRODUCT_MEDIA_SQL)
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE IF EXISTS product_media")
            .await?;
        Ok(())
    }
}
