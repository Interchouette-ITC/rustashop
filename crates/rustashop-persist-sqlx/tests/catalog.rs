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
