//! Integration tests for public and admin category HTTP routes.

use actix_web::{App, test, web};
use rustashop_api::catalog_cache::CatalogCache;
use rustashop_api::{
    AdminApiPrefix, AdminAuthConfig, CategoryListResponse, CategoryResponse, CategoryTreeResponse,
    CommerceFrontConfig, ProductListResponse, commerce_http_kernel, configure_serenade_front,
    routes,
};
use rustashop_persist::CatalogRepository;

const SCHEMA_LOCK: i64 = 874_512;
const ADMIN_TOKEN: &str = "cat-admin-tok";
const APPAREL_ID: &str = "11111111-1111-1111-1111-111111111111";

#[actix_web::test]
#[allow(clippy::too_many_lines)]
async fn public_and_admin_category_lifecycle() {
    let Ok(_) = std::env::var("DATABASE_URL") else {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    };
    let catalog = exclusive_seeded_catalog().await;
    let cache = CatalogCache::with_ttl(None);
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog),
                catalog_cache: Some(cache.clone()),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;

    // Public tree (cold + cached)
    let tree_req = test::TestRequest::get().uri("/v1/categories").to_request();
    let tree_resp = test::call_service(&app, tree_req).await;
    assert_eq!(tree_resp.status(), 200);
    let tree: CategoryTreeResponse = test::read_body_json(tree_resp).await;
    assert_eq!(tree.items.len(), 1);
    assert_eq!(tree.items[0].slug, "apparel");

    let tree_cached = test::call_service(
        &app,
        test::TestRequest::get().uri("/v1/categories").to_request(),
    )
    .await;
    assert_eq!(tree_cached.status(), 200);

    // Public products by category slug (cold + cached + 404)
    let prods_resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/categories/apparel/products?limit=2&offset=0")
            .to_request(),
    )
    .await;
    assert_eq!(prods_resp.status(), 200);
    let prods: ProductListResponse = test::read_body_json(prods_resp).await;
    assert_eq!(prods.items.len(), 2);

    let prods_cached = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/categories/apparel/products?limit=2&offset=0")
            .to_request(),
    )
    .await;
    assert_eq!(prods_cached.status(), 200);

    let missing_slug = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/categories/does-not-exist/products")
            .to_request(),
    )
    .await;
    assert_eq!(missing_slug.status(), 404);

    // Admin auth required for POST/PATCH/DELETE
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/v1/admin/categories")
                .set_json(serde_json::json!({"name": "Home"}))
                .to_request(),
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&format!("/v1/admin/categories/{APPAREL_ID}"))
                .set_json(serde_json::json!({"name": "Updated"}))
                .to_request(),
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::delete()
                .uri(&format!("/v1/admin/categories/{APPAREL_ID}"))
                .to_request(),
        )
        .await
        .status(),
        401
    );

    // Create root & child category
    let create_resp = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/v1/admin/categories")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"name": "Home & Living"}))
            .to_request(),
    )
    .await;
    assert_eq!(create_resp.status(), 201);
    let home: CategoryResponse = test::read_body_json(create_resp).await;
    assert_eq!(home.slug, "home-living");

    let child_resp = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/v1/admin/categories")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"name": "Mugs", "parent_id": home.id}))
            .to_request(),
    )
    .await;
    assert_eq!(child_resp.status(), 201);
    let mugs: CategoryResponse = test::read_body_json(child_resp).await;
    assert_eq!(mugs.parent_id.as_deref(), Some(home.id.as_str()));

    // Conflict on duplicate root slug
    let dup_resp = test::call_service(
        &app,
        test::TestRequest::post()
            .uri("/v1/admin/categories")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"name": "Duplicate", "slug": "home-living"}))
            .to_request(),
    )
    .await;
    assert_eq!(dup_resp.status(), 409);

    // Invalid JSON / invalid domain input
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/v1/admin/categories")
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_payload("{bad")
                .to_request(),
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/v1/admin/categories")
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"name": "   "}))
                .to_request(),
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/v1/admin/categories")
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"name": "!!!"}))
                .to_request(),
        )
        .await
        .status(),
        422
    );

    // Cache was invalidated by create: tree now has 2 roots
    let tree2: CategoryTreeResponse = test::read_body_json(
        test::call_service(
            &app,
            test::TestRequest::get().uri("/v1/categories").to_request(),
        )
        .await,
    )
    .await;
    assert_eq!(tree2.items.len(), 2);
    assert_eq!(tree2.items[1].children.len(), 1);
    assert_eq!(tree2.items[1].children[0].slug, "mugs");

    // Rename & move via PATCH and PUT
    let patch_resp = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/categories/{}", mugs.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"name": "Ceramic Mugs", "slug": "ceramic-mugs"}))
            .to_request(),
    )
    .await;
    assert_eq!(patch_resp.status(), 200);
    let mugs_renamed: CategoryResponse = test::read_body_json(patch_resp).await;
    assert_eq!(mugs_renamed.slug, "ceramic-mugs");
    assert_eq!(mugs_renamed.name, "Ceramic Mugs");

    // Cycle rejected
    let cycle_resp = test::call_service(
        &app,
        test::TestRequest::put()
            .uri(&format!("/v1/admin/categories/{}", home.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"parent_id": mugs.id}))
            .to_request(),
    )
    .await;
    assert_eq!(cycle_resp.status(), 422);

    // Move mugs to root with parent_id: null
    let root_resp = test::call_service(
        &app,
        test::TestRequest::put()
            .uri(&format!("/v1/admin/categories/{}", mugs.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_json(serde_json::json!({"parent_id": null}))
            .to_request(),
    )
    .await;
    assert_eq!(root_resp.status(), 200);
    let mugs_root: CategoryResponse = test::read_body_json(root_resp).await;
    assert_eq!(mugs_root.parent_id, None);

    // Validation errors on patch
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&format!("/v1/admin/categories/{}", mugs.id))
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_payload("{bad")
                .to_request(),
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&format!("/v1/admin/categories/{}", mugs.id))
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"name": " "}))
                .to_request(),
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&format!("/v1/admin/categories/{}", mugs.id))
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"slug": "!!!"}))
                .to_request(),
        )
        .await
        .status(),
        422
    );

    // Delete & verify 204 then 404
    let del_resp = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/categories/{}", mugs.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(del_resp.status(), 204);

    let del_missing = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/categories/{}", mugs.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(del_missing.status(), 404);

    // Flat admin list still works
    let list_resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/admin/categories")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(list_resp.status(), 200);
    let list: CategoryListResponse = test::read_body_json(list_resp).await;
    assert_eq!(list.items.len(), 2);

    // Verify category_id cleared when deleting apparel with products
    let del_apparel = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/categories/{APPAREL_ID}"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(del_apparel.status(), 204);
    let remaining_prods: ProductListResponse = test::read_body_json(
        test::call_service(
            &app,
            test::TestRequest::get().uri("/v1/products").to_request(),
        )
        .await,
    )
    .await;
    assert!(
        remaining_prods
            .items
            .iter()
            .all(|p| p.category_id.is_none())
    );
}

#[actix_web::test]
async fn categories_without_catalog_return_internal() {
    let prefix = AdminApiPrefix::parse("bk-cat").expect("prefix");
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                admin_prefix: prefix.as_str().to_owned(),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(|cfg| configure_serenade_front(cfg, prefix.as_str())),
    )
    .await;

    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::get().uri("/v1/categories").to_request(),
        )
        .await
        .status(),
        500
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/v1/categories/apparel/products")
                .to_request(),
        )
        .await
        .status(),
        500
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/v1/bk-cat/categories")
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"name": "Test"}))
                .to_request(),
        )
        .await
        .status(),
        500
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&format!("/v1/bk-cat/categories/{APPAREL_ID}"))
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_json(serde_json::json!({"name": "Test"}))
                .to_request(),
        )
        .await
        .status(),
        500
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::delete()
                .uri(&format!("/v1/bk-cat/categories/{APPAREL_ID}"))
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .to_request(),
        )
        .await
        .status(),
        500
    );
}

#[cfg(feature = "persist-sqlx")]
async fn exclusive_seeded_catalog() -> CatalogRepository {
    use rustashop_persist_sqlx::{SqlxCatalogRepository, migrate, seed_catalog};
    use sqlx::postgres::PgPoolOptions;

    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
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
        .expect("drop");
    sqlx::query("CREATE SCHEMA public")
        .execute(&pool)
        .await
        .expect("create");
    migrate(&pool).await.expect("migrate");
    seed_catalog(&pool).await.expect("seed");
    SqlxCatalogRepository::new(pool)
}

#[cfg(feature = "persist-seaorm")]
async fn exclusive_seeded_catalog() -> CatalogRepository {
    use rustashop_persist_seaorm::{SeaOrmCatalogRepository, migrate, seed_catalog};
    use sea_orm::{ConnectOptions, ConnectionTrait, Database};

    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let mut options = ConnectOptions::new(url);
    options.max_connections(1);
    let db = Database::connect(options).await.expect("connect");
    db.execute_unprepared(&format!("SELECT pg_advisory_lock({SCHEMA_LOCK})"))
        .await
        .expect("lock");
    db.execute_unprepared("DROP SCHEMA public CASCADE; CREATE SCHEMA public")
        .await
        .expect("reset");
    migrate(&db).await.expect("migrate");
    seed_catalog(&db).await.expect("seed");
    SeaOrmCatalogRepository::new(db)
}

#[actix_web::test]
async fn public_category_routes_work_without_cache() {
    let Ok(_) = std::env::var("DATABASE_URL") else {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    };
    let catalog = exclusive_seeded_catalog().await;
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog),
                catalog_cache: None,
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::get().uri("/v1/categories").to_request(),
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/v1/categories/apparel/products")
                .to_request(),
        )
        .await
        .status(),
        200
    );
}
