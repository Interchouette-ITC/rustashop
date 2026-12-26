//! Integration tests for the `SQLx` catalog repository.

use rustashop_domain::{CategoryRepository, ProductRepository};
use rustashop_persist_sqlx::{SqlxCatalogRepository, migrate};
use serenade_contracts::PageRequest;
use sqlx::postgres::{PgPool, PgPoolOptions};

const SCHEMA_LOCK: i64 = 874_512;
const HOODIE_PRODUCT: &str = "22222222-2222-2222-2222-222222222221";
const APPAREL: &str = "11111111-1111-1111-1111-111111111111";
const CHILD_CATEGORY: &str = "11111111-1111-1111-1111-111111111112";

async fn exclusive_catalog() -> Option<(PgPool, SqlxCatalogRepository)> {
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
        "INSERT INTO category (id, slug, name) VALUES ('11111111-1111-1111-1111-111111111111', 'apparel', 'Apparel')",
    )
    .execute(&pool)
    .await
    .expect("seed category");
    sqlx::query(
        "INSERT INTO category (id, parent_id, slug, name) VALUES ($1::uuid, $2::uuid, 'tees', 'Tees')",
    )
    .bind(CHILD_CATEGORY)
    .bind(APPAREL)
    .execute(&pool)
    .await
    .expect("seed child category");
    sqlx::query(
        "INSERT INTO product (id, category_id, slug, name, enabled) VALUES
         ('22222222-2222-2222-2222-222222222221', '11111111-1111-1111-1111-111111111111', 'hoodie', 'Hoodie', TRUE),
         ('22222222-2222-2222-2222-222222222229', '11111111-1111-1111-1111-111111111111', 'retired', 'Retired', FALSE)",
    )
    .execute(&pool)
    .await
    .expect("seed products");
    sqlx::query(
        "INSERT INTO product_variant (id, product_id, sku, name, price_minor, currency, stock_quantity) VALUES
         ('33333333-3333-3333-3333-333333333331', '22222222-2222-2222-2222-222222222221', 'HOODIE-M', 'Medium', 4500, 'EUR', 8)",
    )
    .execute(&pool)
    .await
    .expect("seed variant");
    Some((pool.clone(), SqlxCatalogRepository::new(pool)))
}

async fn unlock(pool: &PgPool) {
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(SCHEMA_LOCK)
        .execute(pool)
        .await
        .expect("unlock");
}

#[tokio::test]
async fn sqlx_catalog_lists_and_finds_seeded_rows() {
    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let product = ProductRepository::find_by_slug(&repo, "hoodie")
        .await
        .expect("slug")
        .expect("hoodie");
    assert_eq!(product.name, "Hoodie");
    let normalized = ProductRepository::find_by_slug(&repo, "Hoodie!")
        .await
        .expect("normalized slug")
        .expect("hoodie via normalize");
    assert_eq!(normalized.id, product.id);
    assert!(
        ProductRepository::find_by_slug(&repo, "!!!")
            .await
            .expect("empty slug")
            .is_none()
    );
    let by_id = ProductRepository::find_by_id(&repo, &product.id)
        .await
        .expect("id")
        .expect("row");
    assert_eq!(by_id.slug, "hoodie");
    let bad_id = "not-a-uuid".to_owned();
    let missing_id = "00000000-0000-0000-0000-000000000000".to_owned();
    assert!(ProductRepository::find_by_id(&repo, &bad_id).await.is_err());
    assert!(
        ProductRepository::find_by_id(&repo, &missing_id)
            .await
            .expect("miss")
            .is_none()
    );

    let listed = ProductRepository::list(&repo, PageRequest::first(10))
        .await
        .expect("list");
    assert_eq!(listed.len(), 1);
    let all = repo
        .list_all_products(PageRequest::first(10))
        .await
        .expect("list all");
    assert_eq!(all.len(), 2);

    let variants = repo
        .list_variants_for_product(HOODIE_PRODUCT)
        .await
        .expect("variants");
    assert_eq!(variants.len(), 1);
    assert_eq!(variants[0].sku, "HOODIE-M");
    assert!(repo.list_variants_for_product("bad-id").await.is_err());
    unlock(&pool).await;
}

#[tokio::test]
async fn sqlx_catalog_category_parent_paths() {
    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let category = CategoryRepository::find_by_slug(&repo, "apparel", None)
        .await
        .expect("category slug")
        .expect("apparel");
    assert_eq!(category.name, "Apparel");
    let category_by_id = CategoryRepository::find_by_id(&repo, &category.id)
        .await
        .expect("category id")
        .expect("apparel by id");
    assert_eq!(category_by_id.slug, "apparel");
    let bad_id = "not-a-uuid".to_owned();
    assert!(
        CategoryRepository::find_by_id(&repo, &bad_id)
            .await
            .is_err()
    );

    let apparel = APPAREL.to_owned();
    let child = CategoryRepository::find_by_slug(&repo, "tees", Some(&apparel))
        .await
        .expect("child slug")
        .expect("tees");
    assert_eq!(child.id, CHILD_CATEGORY);
    let under_parent =
        CategoryRepository::list_children(&repo, Some(&apparel), PageRequest::first(10))
            .await
            .expect("children under parent");
    assert_eq!(under_parent.len(), 1);
    assert_eq!(under_parent[0].slug, "tees");

    let children = CategoryRepository::list_children(&repo, None, PageRequest::first(10))
        .await
        .expect("children");
    assert_eq!(children.len(), 1);
    unlock(&pool).await;
}

#[tokio::test]
async fn list_variants_rejects_corrupt_currency() {
    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    sqlx::query("UPDATE product_variant SET currency = 'ZZ' WHERE product_id = $1::uuid")
        .bind(HOODIE_PRODUCT)
        .execute(&pool)
        .await
        .expect("corrupt");
    let err = repo
        .list_variants_for_product(HOODIE_PRODUCT)
        .await
        .expect_err("bad currency");
    assert!(matches!(
        err,
        serenade_contracts::PersistenceError::Internal { .. }
    ));
    unlock(&pool).await;
}

#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn sqlx_catalog_crud_and_order_snapshot_safety() {
    use rustashop_domain::{
        Currency, NewProduct, NewProductVariant, UpdateProduct, UpdateProductVariant,
        UpsertProductVariant,
    };
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };

    let categories = repo
        .list_all_categories(PageRequest::first(10))
        .await
        .expect("list categories");
    assert_eq!(categories.len(), 2);

    // Create product with one variant.
    let new_product = NewProduct::try_new(
        Some(APPAREL),
        None,
        "Plush Owl",
        Some("Soft owl"),
        false,
        vec![NewProductVariant::try_new("OWL-S", Some("Small"), 1990, "EUR", 10).unwrap()],
    )
    .unwrap();
    let (created, variants) = repo.create_product(&new_product).await.expect("create");
    assert_eq!(created.slug, "plush-owl");
    assert!(!created.enabled);
    assert_eq!(variants.len(), 1);

    // Duplicate slug rejected with Conflict.
    assert!(matches!(
        repo.create_product(&new_product).await,
        Err(PersistenceError::Conflict {
            constraint: "product_slug"
        })
    ));

    // Create variant; duplicate SKU rejected.
    let second = repo
        .create_variant(
            &created.id,
            &NewProductVariant::try_new("OWL-L", Some("Large"), 2990, "EUR", 4).unwrap(),
        )
        .await
        .expect("create variant");
    assert!(matches!(
        repo.create_variant(
            &created.id,
            &NewProductVariant::try_new("OWL-L", None, 100, "EUR", 1).unwrap(),
        )
        .await,
        Err(PersistenceError::Conflict {
            constraint: "product_variant_sku"
        })
    ));

    // Update product metadata + inline variant upsert + clear category.
    let (updated, updated_vars) = repo
        .update_product(
            &created.id,
            &UpdateProduct {
                category_id: Some(None),
                name: Some("Plush Owl Deluxe".to_owned()),
                enabled: Some(true),
                variants: Some(vec![
                    UpsertProductVariant::Update {
                        id: variants[0].id.clone(),
                        patch: UpdateProductVariant {
                            price_minor: Some(2190),
                            stock_quantity: Some(7),
                            ..UpdateProductVariant::default()
                        },
                    },
                    UpsertProductVariant::Create(
                        NewProductVariant::try_new("OWL-XL", None, 3990, "EUR", 2).unwrap(),
                    ),
                ]),
                ..UpdateProduct::default()
            },
        )
        .await
        .expect("update");
    assert_eq!(updated.category_id, None);
    assert_eq!(updated.name, "Plush Owl Deluxe");
    assert!(updated.enabled);
    assert_eq!(updated_vars.len(), 3);

    // Update single variant currency + price.
    let patched_var = repo
        .update_variant(
            &created.id,
            &second.id,
            &UpdateProductVariant {
                price_minor: Some(3200),
                currency: Some(Currency::new("USD").unwrap()),
                ..UpdateProductVariant::default()
            },
        )
        .await
        .expect("update variant");
    assert_eq!(patched_var.price.amount_minor, 3200);
    assert_eq!(patched_var.price.currency.as_str(), "USD");

    // Open cart holds a variant that is deleted directly: cart never blocks admin.
    let mut open_cart = repo
        .create_cart(&Currency::new("EUR").unwrap())
        .await
        .expect("open cart");
    let open_line = rustashop_domain::CartLine::from_variant(
        "44444444-4444-4444-4444-444444444440".to_owned(),
        open_cart.id.clone(),
        &updated_vars[2],
        updated.name.clone(),
        1,
    )
    .expect("open line");
    open_cart.upsert_line(open_line).expect("add open line");
    repo.save_cart(&open_cart).await.expect("save open cart");
    let affected = repo
        .delete_variant(&created.id, &updated_vars[2].id)
        .await
        .expect("delete variant in open cart");
    assert_eq!(affected, vec![open_cart.id.clone()]);
    let reloaded_open = repo
        .find_cart_by_id(&open_cart.id)
        .await
        .expect("reload open cart")
        .expect("open cart exists");
    assert_eq!(reloaded_open.lines.len(), 0);

    // Checkout cart -> order snapshots product_name & SKU.
    let mut cart = repo
        .create_cart(&Currency::new("EUR").unwrap())
        .await
        .expect("cart");
    let line = rustashop_domain::CartLine::from_variant(
        "44444444-4444-4444-4444-444444444441".to_owned(),
        cart.id.clone(),
        &updated_vars[0],
        updated.name.clone(),
        1,
    )
    .expect("line");
    cart.upsert_line(line).expect("add line");
    repo.save_cart(&cart).await.expect("save cart");
    let order = repo
        .checkout_cart(&cart.id, Some("idem-del"))
        .await
        .expect("order");
    assert_eq!(order.lines.len(), 1);
    let order_line_id = order.lines[0].id.clone();

    // Put variant in another open cart, then delete product -> succeeds and removes open line.
    let mut cart2 = repo
        .create_cart(&Currency::new("EUR").unwrap())
        .await
        .expect("cart2");
    cart2
        .upsert_line(
            rustashop_domain::CartLine::from_variant(
                "44444444-4444-4444-4444-444444444442".to_owned(),
                cart2.id.clone(),
                &updated_vars[0],
                updated.name.clone(),
                2,
            )
            .expect("line2"),
        )
        .expect("add line2");
    repo.save_cart(&cart2).await.expect("save cart2");

    // Delete product succeeds, reports cart2 as affected, and keeps order_line snapshot intact.
    let affected_prod = repo
        .delete_product(&created.id)
        .await
        .expect("delete product");
    assert_eq!(affected_prod, vec![cart2.id.clone()]);
    let reloaded_cart2 = repo
        .find_cart_by_id(&cart2.id)
        .await
        .expect("reload cart2")
        .expect("cart2 exists");
    assert_eq!(reloaded_cart2.lines.len(), 0);
    let (snap_name, snap_sku, snap_price, snap_vid): (String, String, i64, Option<String>) =
        sqlx::query_as(
            "SELECT product_name, variant_sku, unit_price_minor, variant_id::text
             FROM order_line WHERE id = $1::uuid",
        )
        .bind(&order_line_id)
        .fetch_one(&pool)
        .await
        .expect("order line snapshot");
    assert_eq!(snap_name, "Plush Owl Deluxe");
    assert_eq!(snap_sku, "OWL-L");
    assert_eq!(snap_price, 2990);
    assert_eq!(snap_vid, None);

    unlock(&pool).await;
}

#[tokio::test]
async fn admin_catalog_validation_and_not_found() {
    use rustashop_domain::{NewProduct, NewProductVariant, UpdateProduct, UpdateProductVariant};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    assert!(matches!(
        repo.create_product(&NewProduct {
            category_id: None,
            slug: "empty".into(),
            name: "Empty".into(),
            description: None,
            enabled: true,
            variants: Vec::new(),
        })
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let missing = "99999999-9999-9999-9999-999999999999";
    assert!(matches!(
        repo.create_product(&NewProduct {
            category_id: Some(missing.into()),
            slug: "bad-cat".into(),
            name: "Bad Cat".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("BC-1", None, 100, "EUR", 1).unwrap()],
        })
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let (created, _vars) = repo
        .create_product(&NewProduct {
            category_id: None,
            slug: "edge-prod".into(),
            name: "Edge Prod".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("EDG-1", None, 100, "EUR", 1).unwrap()],
        })
        .await
        .expect("create edge prod");
    let new_v = NewProductVariant::try_new("MISS-1", None, 100, "EUR", 1).unwrap();
    assert!(matches!(
        repo.update_product(missing, &UpdateProduct::default())
            .await,
        Err(PersistenceError::NotFound {
            entity: "product",
            ..
        })
    ));
    assert!(matches!(
        repo.delete_product(missing).await,
        Err(PersistenceError::NotFound {
            entity: "product",
            ..
        })
    ));
    assert!(matches!(
        repo.create_variant(missing, &new_v).await,
        Err(PersistenceError::NotFound {
            entity: "product",
            ..
        })
    ));
    assert!(matches!(
        repo.update_variant(&created.id, missing, &UpdateProductVariant::default())
            .await,
        Err(PersistenceError::NotFound {
            entity: "product_variant",
            ..
        })
    ));
    assert!(matches!(
        repo.delete_variant(&created.id, missing).await,
        Err(PersistenceError::NotFound {
            entity: "product_variant",
            ..
        })
    ));
    unlock(&pool).await;
}

#[tokio::test]
async fn admin_catalog_updates_and_conflicts() {
    use rustashop_domain::{Currency, Money, NewProduct, NewProductVariant, UpdateProduct};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let missing = "99999999-9999-9999-9999-999999999999";
    let (created, vars) = repo
        .create_product(&NewProduct {
            category_id: None,
            slug: "edge-prod".into(),
            name: "Edge Prod".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("EDG-1", None, 100, "EUR", 1).unwrap()],
        })
        .await
        .expect("create");
    let bad_cat = UpdateProduct {
        category_id: Some(Some(missing.into())),
        ..UpdateProduct::default()
    };
    assert!(matches!(
        repo.update_product(&created.id, &bad_cat).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let bad_slug = UpdateProduct {
        slug: Some("   ".into()),
        ..UpdateProduct::default()
    };
    assert!(matches!(
        repo.update_product(&created.id, &bad_slug).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let (updated, _) = repo
        .update_product(
            &created.id,
            &UpdateProduct {
                category_id: Some(Some(APPAREL.into())),
                slug: Some("edge-prod-2".into()),
                description: Some(Some("Desc".into())),
                ..UpdateProduct::default()
            },
        )
        .await
        .expect("update");
    assert_eq!(updated.category_id.as_deref(), Some(APPAREL));
    assert_eq!(updated.description.as_deref(), Some("Desc"));
    let (cleared, _) = repo
        .update_product(
            &created.id,
            &UpdateProduct {
                category_id: Some(Some("   ".into())),
                ..UpdateProduct::default()
            },
        )
        .await
        .expect("clear category");
    assert_eq!(cleared.category_id, None);
    let dup_sku = NewProductVariant::try_new("EDG-1", None, 200, "EUR", 1).unwrap();
    assert!(matches!(
        repo.create_variant(&created.id, &dup_sku).await,
        Err(PersistenceError::Conflict {
            constraint: "product_variant_sku"
        })
    ));
    let bad_sku = NewProductVariant {
        sku: " ".into(),
        name: None,
        price: Money::new(100, Currency::new("EUR").unwrap()),
        stock_quantity: 1,
    };
    assert!(matches!(
        repo.create_variant(&created.id, &bad_sku).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let bad_price = NewProductVariant {
        sku: "FIN-BAD".into(),
        name: None,
        price: Money::new(-1, Currency::new("EUR").unwrap()),
        stock_quantity: 1,
    };
    assert!(matches!(
        repo.create_variant(&created.id, &bad_price).await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let dup_slug = UpdateProduct {
        slug: Some("hoodie".into()),
        ..UpdateProduct::default()
    };
    assert!(matches!(
        repo.update_product(&created.id, &dup_slug).await,
        Err(PersistenceError::Conflict {
            constraint: "product_slug"
        })
    ));
    assert_variant_update_errors(&repo, &created.id, &vars[0].id).await;
    unlock(&pool).await;
}

async fn assert_variant_update_errors(repo: &SqlxCatalogRepository, pid: &str, vid: &str) {
    use rustashop_domain::UpdateProductVariant;
    use serenade_contracts::PersistenceError;

    assert!(matches!(
        repo.update_variant(
            pid,
            vid,
            &UpdateProductVariant {
                sku: Some(" ".into()),
                ..UpdateProductVariant::default()
            }
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_variant(
            pid,
            vid,
            &UpdateProductVariant {
                sku: Some("EDG-OK".into()),
                name: Some(Some(" Named ".into())),
                price_minor: Some(-1),
                ..UpdateProductVariant::default()
            }
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_variant(
            pid,
            vid,
            &UpdateProductVariant {
                stock_quantity: Some(-1),
                ..UpdateProductVariant::default()
            }
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_variant(
            pid,
            vid,
            &UpdateProductVariant {
                sku: Some("HOODIE-M".into()),
                ..UpdateProductVariant::default()
            }
        )
        .await,
        Err(PersistenceError::Conflict {
            constraint: "product_variant_sku"
        })
    ));
}

async fn install_custom_err_fn(pool: &PgPool) {
    sqlx::query(
        "CREATE FUNCTION raise_custom_err() RETURNS trigger AS $$
         BEGIN RAISE EXCEPTION 'custom trigger boom'; END;
         $$ LANGUAGE plpgsql",
    )
    .execute(pool)
    .await
    .expect("fn");
}

async fn restore_schema(pool: &PgPool) {
    sqlx::query("DROP SCHEMA public CASCADE")
        .execute(pool)
        .await
        .expect("drop");
    sqlx::query("CREATE SCHEMA public")
        .execute(pool)
        .await
        .expect("create");
    migrate(pool).await.expect("migrate");
}

#[tokio::test]
async fn admin_catalog_constraint_error_mapping() {
    use rustashop_domain::{NewProduct, NewProductVariant, UpdateProduct};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let (created, _vars) = repo
        .create_product(&NewProduct {
            category_id: None,
            slug: "fault-prod".into(),
            name: "Fault Prod".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("FLT-1", None, 100, "EUR", 1).unwrap()],
        })
        .await
        .expect("create");
    sqlx::query("ALTER TABLE product ADD CONSTRAINT chk_no_bad_name CHECK (name <> 'FORBIDDEN')")
        .execute(&pool)
        .await
        .expect("check");
    assert!(matches!(
        repo.update_product(
            &created.id,
            &UpdateProduct {
                name: Some("FORBIDDEN".into()),
                ..UpdateProduct::default()
            }
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    sqlx::query("CREATE UNIQUE INDEX idx_prod_name_unique ON product (name)")
        .execute(&pool)
        .await
        .expect("unique");
    let dup = NewProduct {
        category_id: None,
        slug: "fault-prod-2".into(),
        name: "Fault Prod".into(),
        description: None,
        enabled: true,
        variants: vec![NewProductVariant::try_new("FLT-2", None, 100, "EUR", 1).unwrap()],
    };
    assert!(matches!(
        repo.create_product(&dup).await,
        Err(PersistenceError::Conflict {
            constraint: "catalog_unique"
        })
    ));
    sqlx::query("ALTER TABLE product DROP CONSTRAINT IF EXISTS chk_no_bad_name")
        .execute(&pool)
        .await
        .expect("drop check");
    sqlx::query("DROP INDEX IF EXISTS idx_prod_name_unique")
        .execute(&pool)
        .await
        .expect("drop unique");
    sqlx::query("CREATE FUNCTION force_bad_fk() RETURNS trigger AS $$ BEGIN NEW.category_id := '88888888-8888-8888-8888-888888888888'::uuid; RETURN NEW; END; $$ LANGUAGE plpgsql").execute(&pool).await.expect("fk fn");
    sqlx::query("CREATE TRIGGER trg_force_bad_fk BEFORE UPDATE OF name ON product FOR EACH ROW WHEN (NEW.name = 'FORCE_FK') EXECUTE FUNCTION force_bad_fk()").execute(&pool).await.expect("fk trg");
    assert!(matches!(
        repo.update_product(
            &created.id,
            &UpdateProduct {
                name: Some("FORCE_FK".into()),
                ..UpdateProduct::default()
            }
        )
        .await,
        Err(PersistenceError::Conflict {
            constraint: "catalog_foreign_key"
        })
    ));
    install_custom_err_fn(&pool).await;
    sqlx::query("CREATE TRIGGER trg_custom_err BEFORE UPDATE OF name ON product FOR EACH ROW WHEN (NEW.name = 'CUSTOM_BOOM') EXECUTE FUNCTION raise_custom_err()").execute(&pool).await.expect("custom trg");
    assert!(matches!(
        repo.update_product(
            &created.id,
            &UpdateProduct {
                name: Some("CUSTOM_BOOM".into()),
                ..UpdateProduct::default()
            }
        )
        .await,
        Err(PersistenceError::Internal { .. })
    ));
    restore_schema(&pool).await;
    unlock(&pool).await;
}

#[tokio::test]
async fn admin_catalog_dropped_table_faults() {
    use rustashop_domain::{NewProduct, NewProductVariant, UpdateProduct, UpdateProductVariant};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let (created, vars) = repo
        .create_product(&NewProduct {
            category_id: None,
            slug: "fault-prod".into(),
            name: "Fault Prod".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("FLT-1", None, 100, "EUR", 1).unwrap()],
        })
        .await
        .expect("create");
    sqlx::query("DROP TABLE cart_line CASCADE")
        .execute(&pool)
        .await
        .expect("drop cart_line");
    assert!(matches!(
        repo.delete_product(&created.id).await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.delete_variant(&created.id, &vars[0].id).await,
        Err(PersistenceError::Internal { .. })
    ));
    sqlx::query("DROP TABLE product_variant CASCADE")
        .execute(&pool)
        .await
        .expect("drop product_variant");
    assert!(matches!(
        repo.update_product(&created.id, &UpdateProduct::default())
            .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.update_variant(&created.id, &vars[0].id, &UpdateProductVariant::default())
            .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.delete_variant(&created.id, &vars[0].id).await,
        Err(PersistenceError::Internal { .. })
    ));
    sqlx::query("DROP TABLE category CASCADE")
        .execute(&pool)
        .await
        .expect("drop category");
    assert!(matches!(
        repo.list_all_categories(PageRequest {
            limit: 10,
            offset: 0
        })
        .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.update_product(
            &created.id,
            &UpdateProduct {
                category_id: Some(Some(APPAREL.into())),
                ..UpdateProduct::default()
            }
        )
        .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert_dropped_product_faults(&pool, &repo, &created.id).await;
    assert!(matches!(
        repo.update_product(&created.id, &UpdateProduct::default())
            .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.delete_product(&created.id).await,
        Err(PersistenceError::Internal { .. })
    ));
    let new_v = NewProductVariant::try_new("X", None, 100, "EUR", 1).unwrap();
    assert!(matches!(
        repo.create_variant(&created.id, &new_v).await,
        Err(PersistenceError::Internal { .. })
    ));
    restore_schema(&pool).await;
    unlock(&pool).await;
}

#[tokio::test]
async fn admin_catalog_delete_trigger_faults() {
    use rustashop_domain::{Currency, NewProduct, NewProductVariant};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    let (created, vars) = repo
        .create_product(&NewProduct {
            category_id: None,
            slug: "trg-prod".into(),
            name: "Trg Prod".into(),
            description: None,
            enabled: true,
            variants: vec![NewProductVariant::try_new("TRG-1", None, 100, "EUR", 1).unwrap()],
        })
        .await
        .expect("create");
    let mut cart = repo
        .create_cart(&Currency::new("EUR").unwrap())
        .await
        .expect("cart");
    cart.upsert_line(
        rustashop_domain::CartLine::from_variant(
            "44444444-4444-4444-4444-444444444459".to_owned(),
            cart.id.clone(),
            &vars[0],
            created.name.clone(),
            1,
        )
        .unwrap(),
    )
    .unwrap();
    repo.save_cart(&cart).await.expect("save cart");
    install_custom_err_fn(&pool).await;
    sqlx::query("CREATE TRIGGER trg_block_cl_del BEFORE DELETE ON cart_line FOR EACH ROW EXECUTE FUNCTION raise_custom_err()").execute(&pool).await.expect("trg cl");
    assert!(matches!(
        repo.delete_product(&created.id).await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.delete_variant(&created.id, &vars[0].id).await,
        Err(PersistenceError::Internal { .. })
    ));
    sqlx::query("DROP TRIGGER trg_block_cl_del ON cart_line")
        .execute(&pool)
        .await
        .expect("drop trg cl");
    sqlx::query("CREATE TRIGGER trg_block_p_del BEFORE DELETE ON product FOR EACH ROW EXECUTE FUNCTION raise_custom_err()").execute(&pool).await.expect("trg p");
    assert!(matches!(
        repo.delete_product(&created.id).await,
        Err(PersistenceError::Internal { .. })
    ));
    sqlx::query("CREATE TRIGGER trg_block_pv_del BEFORE DELETE ON product_variant FOR EACH ROW EXECUTE FUNCTION raise_custom_err()").execute(&pool).await.expect("trg pv");
    assert!(matches!(
        repo.delete_variant(&created.id, &vars[0].id).await,
        Err(PersistenceError::Internal { .. })
    ));
    restore_schema(&pool).await;
    unlock(&pool).await;
}

async fn assert_dropped_product_faults(pool: &PgPool, repo: &SqlxCatalogRepository, pid: &str) {
    use serenade_contracts::PersistenceError;
    sqlx::query("DROP TABLE product CASCADE")
        .execute(pool)
        .await
        .expect("drop product");
    assert!(matches!(
        repo.list_all_products(PageRequest {
            limit: 10,
            offset: 0
        })
        .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.set_product_enabled(pid, false).await,
        Err(PersistenceError::Internal { .. })
    ));
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn category_crud_tree_and_subtree_products() {
    use rustashop_domain::{NewCategory, NewProduct, NewProductVariant, UpdateCategory};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };

    // Create root and child
    let home = repo
        .create_category(&NewCategory::try_new(None, None, "Home & Living").unwrap())
        .await
        .expect("create root");
    assert_eq!(home.slug, "home-living");
    assert_eq!(home.parent_id, None);

    let mugs = repo
        .create_category(&NewCategory::try_new(Some(&home.id), None, "Mugs").unwrap())
        .await
        .expect("create child");
    assert_eq!(mugs.parent_id.as_deref(), Some(home.id.as_str()));

    let travel_mugs = repo
        .create_category(&NewCategory::try_new(Some(&mugs.id), Some("travel"), "Travel").unwrap())
        .await
        .expect("create grandchild");

    // Same slug allowed under different parent
    let other_tees = repo
        .create_category(&NewCategory::try_new(Some(&home.id), Some("tees"), "Home Tees").unwrap())
        .await
        .expect("same slug different parent");
    assert_eq!(other_tees.slug, "tees");

    // Duplicate root slug & sibling slug rejected with category_slug conflict
    assert!(matches!(
        repo.create_category(&NewCategory::try_new(None, Some("home-living"), "Dup").unwrap())
            .await,
        Err(PersistenceError::Conflict {
            constraint: "category_slug"
        })
    ));
    assert!(matches!(
        repo.create_category(&NewCategory::try_new(Some(&home.id), Some("mugs"), "Dup").unwrap())
            .await,
        Err(PersistenceError::Conflict {
            constraint: "category_slug"
        })
    ));

    // Missing parent rejected
    assert!(matches!(
        repo.create_category(
            &NewCategory::try_new(
                Some("00000000-0000-0000-0000-000000000000"),
                None,
                "Bad Parent",
            )
            .unwrap()
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));

    // Create products in child & grandchild (one enabled, one disabled)
    let (cup, _) = repo
        .create_product(
            &NewProduct::try_new(
                Some(&mugs.id),
                None,
                "Stoneware Cup",
                None,
                true,
                vec![NewProductVariant::try_new("CUP-1", None, 1200, "EUR", 5).unwrap()],
            )
            .unwrap(),
        )
        .await
        .expect("create cup");
    let (_grand, _) = repo
        .create_product(
            &NewProduct::try_new(
                Some(&travel_mugs.id),
                None,
                "Travel Flask",
                None,
                true,
                vec![NewProductVariant::try_new("FLK-1", None, 2500, "EUR", 3).unwrap()],
            )
            .unwrap(),
        )
        .await
        .expect("create flask");
    let (_hidden, _) = repo
        .create_product(
            &NewProduct::try_new(
                Some(&mugs.id),
                None,
                "Hidden Mug",
                None,
                false,
                vec![NewProductVariant::try_new("HID-1", None, 1000, "EUR", 1).unwrap()],
            )
            .unwrap(),
        )
        .await
        .expect("create hidden mug");

    // list_category_tree_rows returns all rows
    let all_rows = repo.list_category_tree_rows().await.expect("tree rows");
    assert_eq!(all_rows.len(), 6);

    // Subtree products include descendants, exclude disabled, paginate
    let page = PageRequest {
        limit: 10,
        offset: 0,
    };
    let in_home = repo
        .list_enabled_products_by_category_slug("home-living", page)
        .await
        .expect("home products")
        .expect("home exists");
    assert_eq!(
        in_home.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(),
        vec!["stoneware-cup", "travel-flask"]
    );
    let paged = repo
        .list_enabled_products_by_category_slug(
            "home-living",
            PageRequest {
                limit: 1,
                offset: 1,
            },
        )
        .await
        .expect("paged")
        .expect("exists");
    assert_eq!(paged.len(), 1);
    assert_eq!(paged[0].slug, "travel-flask");
    assert!(
        repo.list_enabled_products_by_category_slug("nope-slug", page)
            .await
            .expect("missing slug")
            .is_none()
    );

    // Update: rename, slug, blank parent->root, self-parent rejected, cycle rejected, missing rejected
    let renamed = repo
        .update_category(
            &travel_mugs.id,
            &UpdateCategory {
                parent_id: Some(Some("   ".to_owned())),
                slug: Some("on-the-go".to_owned()),
                name: Some("On The Go".to_owned()),
            },
        )
        .await
        .expect("rename & move to root");
    assert_eq!(renamed.parent_id, None);
    assert_eq!(renamed.slug, "on-the-go");
    assert_eq!(renamed.name, "On The Go");

    // Move back under mugs, then reject moving home inside mugs (cycle) & self-parent
    let moved_back = repo
        .update_category(
            &travel_mugs.id,
            &UpdateCategory {
                parent_id: Some(Some(mugs.id.clone())),
                ..UpdateCategory::default()
            },
        )
        .await
        .expect("move back");
    assert_eq!(moved_back.parent_id.as_deref(), Some(mugs.id.as_str()));
    assert!(matches!(
        repo.update_category(
            &home.id,
            &UpdateCategory {
                parent_id: Some(Some(home.id.clone())),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_category(
            &home.id,
            &UpdateCategory {
                parent_id: Some(Some(travel_mugs.id.clone())),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    // Invalid name/slug & move to root (Some(None)) & no-op patch
    assert!(matches!(
        repo.update_category(
            &home.id,
            &UpdateCategory {
                name: Some("   ".to_owned()),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.update_category(
            &home.id,
            &UpdateCategory {
                slug: Some("!!!".to_owned()),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    let kept = repo
        .update_category(&home.id, &UpdateCategory::default())
        .await
        .expect("noop update");
    assert_eq!(kept.slug, "home-living");
    let promoted = repo
        .update_category(
            &mugs.id,
            &UpdateCategory {
                parent_id: Some(None),
                ..UpdateCategory::default()
            },
        )
        .await
        .expect("promote to root");
    assert_eq!(promoted.parent_id, None);
    assert!(matches!(
        repo.update_category(
            "00000000-0000-0000-0000-000000000000",
            &UpdateCategory::default(),
        )
        .await,
        Err(PersistenceError::NotFound { .. })
    ));
    // Conflict on update slug to existing root slug
    assert!(matches!(
        repo.update_category(
            &mugs.id,
            &UpdateCategory {
                slug: Some("apparel".to_owned()),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::Conflict {
            constraint: "category_slug"
        })
    ));

    // Delete promotes child to root and sets product.category_id to NULL
    repo.delete_category(&mugs.id).await.expect("delete mugs");
    let child_after = CategoryRepository::find_by_id(&repo, &travel_mugs.id)
        .await
        .expect("find child")
        .expect("child still exists");
    assert_eq!(child_after.parent_id, None);
    let cup_after = ProductRepository::find_by_id(&repo, &cup.id)
        .await
        .expect("find cup")
        .expect("cup still exists");
    assert_eq!(cup_after.category_id, None);
    assert!(matches!(
        repo.delete_category(&mugs.id).await,
        Err(PersistenceError::NotFound { .. })
    ));

    unlock(&pool).await;
}

#[tokio::test]
async fn category_methods_surface_invalid_id_and_db_faults() {
    use rustashop_domain::{NewCategory, UpdateCategory};
    use serenade_contracts::PersistenceError;

    let Some((pool, repo)) = exclusive_catalog().await else {
        return;
    };
    assert!(matches!(
        repo.update_category("not-a-uuid", &UpdateCategory::default())
            .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    assert!(matches!(
        repo.delete_category("not-a-uuid").await,
        Err(PersistenceError::InvalidInput { .. })
    ));

    sqlx::query("DROP TABLE product CASCADE")
        .execute(&pool)
        .await
        .expect("drop product");
    assert!(matches!(
        repo.list_enabled_products_by_category_slug(
            "apparel",
            PageRequest {
                limit: 10,
                offset: 0,
            },
        )
        .await,
        Err(PersistenceError::Internal { .. })
    ));
    // Missing parent on update_category
    assert!(matches!(
        repo.update_category(
            APPAREL,
            &UpdateCategory {
                parent_id: Some(Some("00000000-0000-0000-0000-000000000000".to_owned())),
                ..UpdateCategory::default()
            },
        )
        .await,
        Err(PersistenceError::InvalidInput { .. })
    ));
    sqlx::query("DROP TABLE category CASCADE")
        .execute(&pool)
        .await
        .expect("drop category");
    let page = PageRequest {
        limit: 10,
        offset: 0,
    };
    assert!(matches!(
        repo.list_category_tree_rows().await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.list_enabled_products_by_category_slug("apparel", page)
            .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.create_category(&NewCategory::try_new(None, None, "X").unwrap())
            .await,
        Err(PersistenceError::Internal { .. })
    ));
    assert!(matches!(
        repo.delete_category(APPAREL).await,
        Err(PersistenceError::Internal { .. })
    ));
    restore_schema(&pool).await;
    unlock(&pool).await;
}
