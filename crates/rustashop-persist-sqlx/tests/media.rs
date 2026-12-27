//! Integration tests for `SQLx` product media metadata.

use rustashop_domain::{NewProductMedia, UpdateProductMedia};
use rustashop_persist_sqlx::{SqlxCatalogRepository, migrate};
use serenade_contracts::PersistenceError;
use sqlx::postgres::{PgPool, PgPoolOptions};

const SCHEMA_LOCK: i64 = 874_541;
const HOODIE: &str = "22222222-2222-2222-2222-222222222221";
const MISSING: &str = "99999999-9999-9999-9999-999999999999";

async fn exclusive() -> Option<(PgPool, SqlxCatalogRepository)> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("skip: DATABASE_URL is not set");
        return None;
    };
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect");
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(SCHEMA_LOCK)
        .execute(&pool)
        .await
        .expect("lock");
    sqlx::query("DROP SCHEMA public CASCADE")
        .execute(&pool)
        .await
        .expect("drop schema");
    sqlx::query("CREATE SCHEMA public")
        .execute(&pool)
        .await
        .expect("create schema");
    migrate(&pool).await.expect("migrate");
    sqlx::query(
        "INSERT INTO product (id, slug, name, enabled) VALUES ('22222222-2222-2222-2222-222222222221', 'hoodie', 'Hoodie', TRUE)",
    )
    .execute(&pool)
    .await
    .expect("seed product");
    let repo = SqlxCatalogRepository::new(pool.clone());
    Some((pool, repo))
}

async fn unlock(pool: &PgPool) {
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(SCHEMA_LOCK)
        .execute(pool)
        .await
        .expect("unlock");
}

fn new_media(key: &str, cover: bool) -> NewProductMedia {
    NewProductMedia {
        product_id: HOODIE.to_owned(),
        storage_key: key.to_owned(),
        mime_type: "image/png".to_owned(),
        byte_size: 12,
        alt_text: Some("Front".to_owned()),
        is_cover: cover,
    }
}

#[tokio::test]
async fn media_lifecycle_cover_reorder_and_delete() {
    let Some((pool, repo)) = exclusive().await else {
        return;
    };
    assert_eq!(repo.list_product_media(HOODIE).await.expect("empty"), Vec::<rustashop_domain::ProductMedia>::new());
    let a_id = repo.new_media_id().await.expect("uuid");
    let a = repo
        .insert_product_media(&a_id, &new_media("a.png", false))
        .await
        .expect("insert a");
    assert!(a.is_cover, "first image is the cover");
    assert_eq!(a.position, 0);
    let b_id = repo.new_media_id().await.expect("uuid");
    let b = repo
        .insert_product_media(&b_id, &new_media("b.png", false))
        .await
        .expect("insert b");
    assert!(!b.is_cover);
    assert_eq!(b.position, 1);
    let c_id = repo.new_media_id().await.expect("uuid");
    let c = repo
        .insert_product_media(&c_id, &new_media("c.png", true))
        .await
        .expect("insert c");
    assert!(c.is_cover);

    let list = repo.list_product_media(HOODIE).await.expect("list");
    assert_eq!(list.len(), 3);
    assert_eq!(list.iter().filter(|m| m.is_cover).count(), 1);

    let updated = repo
        .update_product_media(
            HOODIE,
            &b_id,
            &UpdateProductMedia {
                alt_text: Some(None),
                is_cover: Some(true),
            },
        )
        .await
        .expect("update b");
    assert!(updated.is_cover);
    assert_eq!(updated.alt_text, None);
    let unchanged = repo
        .update_product_media(HOODIE, &b_id, &UpdateProductMedia::default())
        .await
        .expect("noop update");
    assert!(unchanged.is_cover);

    let reordered = repo
        .reorder_product_media(HOODIE, &[c_id.clone(), b_id.clone(), a_id.clone()])
        .await
        .expect("reorder");
    let order: Vec<&str> = reordered.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(order, vec![c_id.as_str(), b_id.as_str(), a_id.as_str()]);
    assert!(matches!(
        repo.reorder_product_media(HOODIE, std::slice::from_ref(&c_id)).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.reorder_product_media(MISSING, &[]).await,
        Err(PersistenceError::NotFound { .. })
    ));

    let grouped = repo
        .list_media_for_products(&[HOODIE.to_owned(), "not-a-uuid".to_owned()])
        .await
        .expect("grouped");
    assert_eq!(grouped.len(), 3);
    assert_eq!(repo.list_media_for_products(&[]).await.expect("none"), Vec::<rustashop_domain::ProductMedia>::new());

    let found = repo.find_media(&a_id).await.expect("find").expect("row");
    assert_eq!(found.storage_key, "a.png");
    assert!(repo.find_media(MISSING).await.expect("missing").is_none());

    let mut keys = repo.list_product_media_keys(HOODIE).await.expect("keys");
    keys.sort();
    assert_eq!(keys, vec!["a.png", "b.png", "c.png"]);

    // b is the cover: deleting it promotes the first remaining image (c).
    assert_eq!(repo.delete_product_media(HOODIE, &b_id).await.expect("delete b"), "b.png");
    let list = repo.list_product_media(HOODIE).await.expect("list");
    assert_eq!(list[0].id, c_id);
    assert!(list[0].is_cover);
    assert_eq!(repo.delete_product_media(HOODIE, &a_id).await.expect("delete a"), "a.png");
    assert!(matches!(
        repo.delete_product_media(HOODIE, &a_id).await,
        Err(PersistenceError::NotFound { .. })
    ));
    assert!(matches!(
        repo.update_product_media(HOODIE, MISSING, &UpdateProductMedia::default())
            .await,
        Err(PersistenceError::NotFound { .. })
    ));
    unlock(&pool).await;
}

#[tokio::test]
async fn media_errors_for_missing_products_and_bad_ids() {
    let Some((pool, repo)) = exclusive().await else {
        return;
    };
    assert!(matches!(
        repo.list_product_media(MISSING).await,
        Err(PersistenceError::NotFound { .. })
    ));
    assert!(matches!(
        repo.list_product_media("nope").await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let id = repo.new_media_id().await.expect("uuid");
    let mut input = new_media("x.png", false);
    input.product_id = MISSING.to_owned();
    assert!(matches!(
        repo.insert_product_media(&id, &input).await,
        Err(PersistenceError::NotFound { .. })
    ));
    input.product_id = "nope".to_owned();
    assert!(matches!(
        repo.insert_product_media(&id, &input).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.find_media("nope").await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_product_media("nope", &id, &UpdateProductMedia::default())
            .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.delete_product_media(HOODIE, "nope").await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    

    sqlx::query("DROP TABLE product_media")
        .execute(&pool)
        .await
        .expect("drop media");
    for result in [
        repo.list_product_media(HOODIE).await.err(),
        repo.list_media_for_products(&[HOODIE.to_owned()]).await.err(),
        repo.find_media(&id).await.err(),
        repo.insert_product_media(&id, &new_media("y.png", false)).await.err(),
        repo.update_product_media(HOODIE, &id, &UpdateProductMedia::default()).await.err(),
        repo.delete_product_media(HOODIE, &id).await.err(),
        repo.list_product_media_keys(HOODIE).await.err(),
    ] {
        assert!(matches!(result, Some(PersistenceError::Internal { .. })), "{result:?}");
    }
    assert!(matches!(
        repo.reorder_product_media(HOODIE, &[]).await,
        Err(PersistenceError::Internal { .. })
    ));
    sqlx::query("DROP SCHEMA public CASCADE")
        .execute(&pool)
        .await
        .expect("drop");
    sqlx::query("CREATE SCHEMA public")
        .execute(&pool)
        .await
        .expect("create");
    migrate(&pool).await.expect("migrate");
    unlock(&pool).await;
}
