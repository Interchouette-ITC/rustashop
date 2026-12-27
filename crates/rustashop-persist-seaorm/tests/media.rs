//! Integration tests for `SeaORM` product media metadata.

use rustashop_domain::{NewProductMedia, UpdateProductMedia};
use rustashop_persist_seaorm::{SeaOrmCatalogRepository, migrate};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection};
use serenade_contracts::PersistenceError;

const SCHEMA_LOCK: i64 = 874_542;
const HOODIE: &str = "22222222-2222-2222-2222-222222222221";
const MISSING: &str = "99999999-9999-9999-9999-999999999999";

async fn exclusive() -> Option<(DatabaseConnection, SeaOrmCatalogRepository)> {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("skip: DATABASE_URL is not set");
        return None;
    };
    let mut options = ConnectOptions::new(url);
    options.max_connections(1);
    let pool = Database::connect(options).await.expect("connect");
    pool.execute_unprepared(&format!("SELECT pg_advisory_lock({SCHEMA_LOCK})"))
        .await
        .expect("lock");
    pool.execute_unprepared("DROP SCHEMA public CASCADE")
        .await
        .expect("drop schema");
    pool.execute_unprepared("CREATE SCHEMA public")
        .await
        .expect("create schema");
    migrate(&pool).await.expect("migrate");
    pool.execute_unprepared(
        "INSERT INTO product (id, slug, name, enabled) VALUES ('22222222-2222-2222-2222-222222222221', 'hoodie', 'Hoodie', TRUE)",).await
    .expect("seed product");
    let repo = SeaOrmCatalogRepository::new(pool.clone());
    Some((pool, repo))
}

async fn unlock(pool: &DatabaseConnection) {
    pool.execute_unprepared(&format!("SELECT pg_advisory_unlock({SCHEMA_LOCK})"))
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

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn media_lifecycle_cover_reorder_and_delete() {
    let Some((pool, repo)) = exclusive().await else {
        return;
    };
    assert_eq!(
        repo.list_product_media(HOODIE).await.expect("empty"),
        Vec::<rustashop_domain::ProductMedia>::new()
    );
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
        repo.reorder_product_media(HOODIE, std::slice::from_ref(&c_id))
            .await,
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
    assert_eq!(
        repo.list_media_for_products(&[]).await.expect("none"),
        Vec::<rustashop_domain::ProductMedia>::new()
    );

    let found = repo.find_media(&a_id).await.expect("find").expect("row");
    assert_eq!(found.storage_key, "a.png");
    assert!(repo.find_media(MISSING).await.expect("missing").is_none());

    let mut keys = repo.list_product_media_keys(HOODIE).await.expect("keys");
    keys.sort();
    assert_eq!(keys, vec!["a.png", "b.png", "c.png"]);

    // b is the cover: deleting it promotes the first remaining image (c).
    assert_eq!(
        repo.delete_product_media(HOODIE, &b_id)
            .await
            .expect("delete b"),
        "b.png"
    );
    let list = repo.list_product_media(HOODIE).await.expect("list");
    assert_eq!(list[0].id, c_id);
    assert!(list[0].is_cover);
    assert_eq!(
        repo.delete_product_media(HOODIE, &a_id)
            .await
            .expect("delete a"),
        "a.png"
    );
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

    pool.execute_unprepared("DROP TABLE product_media")
        .await
        .expect("drop media");
    for result in [
        repo.list_product_media(HOODIE).await.err(),
        repo.list_media_for_products(&[HOODIE.to_owned()])
            .await
            .err(),
        repo.find_media(&id).await.err(),
        repo.insert_product_media(&id, &new_media("y.png", false))
            .await
            .err(),
        repo.update_product_media(HOODIE, &id, &UpdateProductMedia::default())
            .await
            .err(),
        repo.delete_product_media(HOODIE, &id).await.err(),
        repo.list_product_media_keys(HOODIE).await.err(),
    ] {
        assert!(
            matches!(result, Some(PersistenceError::Internal { .. })),
            "{result:?}"
        );
    }
    assert!(matches!(
        repo.reorder_product_media(HOODIE, &[]).await,
        Err(PersistenceError::Internal { .. })
    ));
    pool.execute_unprepared("DROP SCHEMA public CASCADE")
        .await
        .expect("drop");
    pool.execute_unprepared("CREATE SCHEMA public")
        .await
        .expect("create");
    migrate(&pool).await.expect("migrate");
    unlock(&pool).await;
}

async fn exec(pool: &DatabaseConnection, sql: &str) {
    pool.execute_unprepared(sql).await.expect("exec");
}

async fn insert_three(repo: &SeaOrmCatalogRepository) -> Vec<String> {
    let mut ids = Vec::new();
    for key in ["t-a.png", "t-b.png", "t-c.png"] {
        let id = repo.new_media_id().await.expect("uuid");
        repo.insert_product_media(&id, &new_media(key, false))
            .await
            .expect("insert");
        ids.push(id);
    }
    ids
}

async fn fail_updates_when(pool: &DatabaseConnection, condition: &str) {
    exec(
        pool,
        "CREATE OR REPLACE FUNCTION media_test_fail() RETURNS trigger LANGUAGE plpgsql AS $fn$ BEGIN RAISE EXCEPTION 'media test failure'; END $fn$",
    )
    .await;
    exec(
        pool,
        "DROP TRIGGER IF EXISTS media_test_fail ON product_media",
    )
    .await;
    exec(
        pool,
        &format!(
            "CREATE TRIGGER media_test_fail BEFORE UPDATE ON product_media FOR EACH ROW WHEN ({condition}) EXECUTE FUNCTION media_test_fail()"
        ),
    )
    .await;
}

const fn is_internal<T: std::fmt::Debug>(result: &Result<T, PersistenceError>) -> bool {
    matches!(result, Err(PersistenceError::Internal { .. }))
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn media_statement_failures_and_invalid_uuid_mapping() {
    let Some((pool, repo)) = exclusive().await else {
        return;
    };

    // Dropping the product table makes the product existence checks fail.
    exec(&pool, "DROP TABLE product CASCADE").await;
    assert!(is_internal(&repo.list_product_media(HOODIE).await));
    let id = repo.new_media_id().await.expect("uuid");
    assert!(is_internal(
        &repo
            .insert_product_media(&id, &new_media("x.png", false))
            .await
    ));
    exec(&pool, "DROP SCHEMA public CASCADE").await;
    exec(&pool, "CREATE SCHEMA public").await;
    migrate(&pool).await.expect("migrate");
    exec(
        &pool,
        "INSERT INTO product (id, slug, name, enabled) VALUES ('22222222-2222-2222-2222-222222222221', 'hoodie', 'Hoodie', TRUE)",
    )
    .await;

    // A database error mentioning an invalid UUID syntax maps to InvalidInput.
    exec(
        &pool,
        "CREATE FUNCTION media_test_uuid() RETURNS trigger LANGUAGE plpgsql AS $fn$ BEGIN RAISE EXCEPTION 'invalid input syntax for type uuid'; END $fn$",
    )
    .await;
    exec(
        &pool,
        "CREATE TRIGGER media_test_uuid BEFORE INSERT ON product_media FOR EACH ROW EXECUTE FUNCTION media_test_uuid()",
    )
    .await;
    let id = repo.new_media_id().await.expect("uuid");
    let result = repo
        .insert_product_media(&id, &new_media("u.png", false))
        .await;
    assert!(
        matches!(result, Err(PersistenceError::InvalidInput { .. })),
        "{result:?}"
    );
    exec(&pool, "DROP TRIGGER media_test_uuid ON product_media").await;

    let ids = insert_three(&repo).await;

    // Clearing the previous covers fails while inserting a new cover.
    fail_updates_when(&pool, "OLD.is_cover AND NOT NEW.is_cover").await;
    let id = repo.new_media_id().await.expect("uuid");
    let result = repo
        .insert_product_media(&id, &new_media("t-d.png", true))
        .await;
    assert!(is_internal(&result), "{result:?}");

    // Clearing covers fails while promoting another image to cover.
    let result = repo
        .update_product_media(
            HOODIE,
            &ids[1],
            &UpdateProductMedia {
                alt_text: None,
                is_cover: Some(true),
            },
        )
        .await;
    assert!(is_internal(&result), "{result:?}");

    // Promoting the image itself to cover fails.
    fail_updates_when(&pool, "NOT OLD.is_cover AND NEW.is_cover").await;
    let result = repo
        .update_product_media(
            HOODIE,
            &ids[1],
            &UpdateProductMedia {
                alt_text: None,
                is_cover: Some(true),
            },
        )
        .await;
    assert!(is_internal(&result), "{result:?}");

    // Deleting the cover row fails.
    exec(
        &pool,
        "DROP TRIGGER IF EXISTS media_test_fail ON product_media",
    )
    .await;
    exec(
        &pool,
        "CREATE FUNCTION media_test_nodelete() RETURNS trigger LANGUAGE plpgsql AS $fn$ BEGIN RAISE EXCEPTION 'media test failure'; END $fn$",
    )
    .await;
    exec(
        &pool,
        "CREATE TRIGGER media_test_nodelete BEFORE DELETE ON product_media FOR EACH ROW EXECUTE FUNCTION media_test_nodelete()",
    )
    .await;
    let result = repo.delete_product_media(HOODIE, &ids[0]).await;
    assert!(is_internal(&result), "{result:?}");
    exec(&pool, "DROP TRIGGER media_test_nodelete ON product_media").await;

    // Promoting the next image fails after deleting the cover.
    fail_updates_when(&pool, "NOT OLD.is_cover AND NEW.is_cover").await;
    let result = repo.delete_product_media(HOODIE, &ids[0]).await;
    assert!(is_internal(&result), "{result:?}");

    // Reloading a row fails when a trigger removes it during the update.
    exec(
        &pool,
        "DROP TRIGGER IF EXISTS media_test_fail ON product_media",
    )
    .await;
    exec(
        &pool,
        "CREATE FUNCTION media_test_remove() RETURNS trigger LANGUAGE plpgsql AS $fn$ BEGIN DELETE FROM product_media WHERE id = NEW.id; RETURN NULL; END $fn$",
    )
    .await;
    exec(
        &pool,
        "CREATE TRIGGER media_test_remove AFTER UPDATE ON product_media FOR EACH ROW EXECUTE FUNCTION media_test_remove()",
    )
    .await;
    let result = repo
        .update_product_media(
            HOODIE,
            &ids[2],
            &UpdateProductMedia {
                alt_text: Some(Some("Gone".to_owned())),
                is_cover: None,
            },
        )
        .await;
    assert!(
        matches!(result, Err(PersistenceError::NotFound { .. })),
        "{result:?}"
    );
    let result = repo
        .update_product_media(
            HOODIE,
            &ids[1],
            &UpdateProductMedia {
                alt_text: None,
                is_cover: Some(true),
            },
        )
        .await;
    assert!(result.is_err(), "{result:?}");
    exec(
        &pool,
        "DROP TRIGGER IF EXISTS media_test_remove ON product_media",
    )
    .await;
    exec(&pool, "DELETE FROM product_media").await;
    let ids = insert_three(&repo).await;
    exec(
        &pool,
        "CREATE FUNCTION media_test_remove_others() RETURNS trigger LANGUAGE plpgsql AS $fn$ BEGIN DELETE FROM product_media WHERE id <> NEW.id; RETURN NULL; END $fn$",
    )
    .await;
    exec(
        &pool,
        "CREATE TRIGGER media_test_remove_others AFTER UPDATE ON product_media FOR EACH ROW EXECUTE FUNCTION media_test_remove_others()",
    )
    .await;
    let reversed: Vec<String> = ids.iter().rev().cloned().collect();
    let result = repo.reorder_product_media(HOODIE, &reversed).await;
    assert!(result.is_err(), "{result:?}");
    exec(
        &pool,
        "DROP TRIGGER IF EXISTS media_test_remove ON product_media",
    )
    .await;

    // An invalid product id yields no storage keys.
    assert_eq!(
        repo.list_product_media_keys("nope").await.expect("keys"),
        Vec::<String>::new()
    );

    exec(&pool, "DROP SCHEMA public CASCADE").await;
    exec(&pool, "CREATE SCHEMA public").await;
    migrate(&pool).await.expect("migrate");
    unlock(&pool).await;
}
