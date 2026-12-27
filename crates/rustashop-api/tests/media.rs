//! Integration tests for product media HTTP routes (issue #402).

use actix_web::{App, test, web};
use rustashop_api::{
    AdminAuthConfig, CommerceFrontConfig, MediaStore, ProductDetailResponse, ProductListResponse,
    ProductMediaListResponse, ProductMediaResponse, commerce_http_kernel, routes,
};
use rustashop_persist::CatalogRepository;

const SCHEMA_LOCK: i64 = 874_543;
const ADMIN_TOKEN: &str = "test-admin-token";
const HOODIE: &str = "22222222-2222-2222-2222-222222222221";
const MISSING: &str = "99999999-9999-9999-9999-999999999999";

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-test-bytes";

fn multipart(parts: &[(&str, Option<&str>, &[u8])], boundary: &str) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, filename, data) in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match filename {
            Some(filename) => body.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            ),
            None => body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            ),
        }
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

fn temp_media_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../var/test-media")
        .join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[cfg(feature = "persist-sqlx")]
async fn exclusive_seeded_catalog() -> CatalogRepository {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let pool = sqlx::postgres::PgPoolOptions::new()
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
    rustashop_persist_sqlx::migrate(&pool)
        .await
        .expect("migrate");
    rustashop_persist_sqlx::seed_catalog(&pool)
        .await
        .expect("seed");
    CatalogRepository::new(pool)
}

#[cfg(feature = "persist-seaorm")]
async fn exclusive_seeded_catalog() -> CatalogRepository {
    use sea_orm::ConnectionTrait;
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = sea_orm::Database::connect(&url).await.expect("connect");
    db.execute_unprepared(&format!("SELECT pg_advisory_lock({SCHEMA_LOCK})"))
        .await
        .expect("lock");
    db.execute_unprepared("DROP SCHEMA public CASCADE; CREATE SCHEMA public")
        .await
        .expect("reset schema");
    rustashop_persist_seaorm::migrate(&db)
        .await
        .expect("migrate");
    rustashop_persist_seaorm::seed_catalog(&db)
        .await
        .expect("seed");
    CatalogRepository::new(db)
}

macro_rules! upload_request {
    ($product:expr, $body:expr) => {
        test::TestRequest::post()
            .uri(&format!("/v1/admin/products/{}/media", $product))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .insert_header(("Content-Type", "multipart/form-data; boundary=rustashop"))
            .set_payload($body)
            .to_request()
    };
}

#[actix_web::test]
async fn media_upload_list_serve_reorder_patch_delete() {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    }
    let catalog = exclusive_seeded_catalog().await;
    let dir = temp_media_dir("flow");
    let app = test::init_service(
        App::new()
            .app_data(web::PayloadConfig::new(6 * 1024 * 1024))
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(dir.clone()),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;

    let empty = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{HOODIE}/media"))
            .to_request(),
    )
    .await;
    assert_eq!(empty.status(), 200);
    let empty: ProductMediaListResponse = test::read_body_json(empty).await;
    assert_eq!(empty.items, Vec::new());

    let denied = test::call_service(
        &app,
        test::TestRequest::post()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .to_request(),
    )
    .await;
    assert_eq!(denied.status(), 401);

    let body = multipart(
        &[
            ("file", Some("front.png"), PNG),
            ("alt_text", None, b"Front view"),
        ],
        "rustashop",
    );
    let created = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(created.status(), 201);
    let first: ProductMediaResponse = test::read_body_json(created).await;
    assert!(first.is_cover);
    assert_eq!(first.alt_text.as_deref(), Some("Front view"));
    assert_eq!(first.mime_type, "image/png");
    assert_eq!(first.url, format!("/v1/media/{}", first.id));

    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
    let body = multipart(&[("file", Some("back.jpg"), &jpeg)], "rustashop");
    let created = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(created.status(), 201);
    let second: ProductMediaResponse = test::read_body_json(created).await;
    assert!(!second.is_cover);
    assert_eq!(second.position, 1);

    let served =
        test::call_service(&app, test::TestRequest::get().uri(&first.url).to_request()).await;
    assert_eq!(served.status(), 200);
    assert_eq!(
        served
            .headers()
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap(),
        "image/png"
    );
    let bytes = test::read_body(served).await;
    assert_eq!(&bytes[..], PNG);

    let detail = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{HOODIE}"))
            .to_request(),
    )
    .await;
    let detail: ProductDetailResponse = test::read_body_json(detail).await;
    assert_eq!(detail.images.len(), 2);

    let list = test::call_service(
        &app,
        test::TestRequest::get().uri("/v1/products").to_request(),
    )
    .await;
    let list: ProductListResponse = test::read_body_json(list).await;
    let hoodie = list.items.iter().find(|p| p.id == HOODIE).expect("hoodie");
    assert_eq!(hoodie.images.len(), 2);
    assert!(
        list.items
            .iter()
            .filter(|p| p.id != HOODIE)
            .all(|p| p.images.is_empty())
    );

    let admin_list = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/admin/products")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    let admin_list: ProductListResponse = test::read_body_json(admin_list).await;
    assert_eq!(
        admin_list
            .items
            .iter()
            .find(|p| p.id == HOODIE)
            .expect("hoodie")
            .images
            .len(),
        2
    );
    let admin_detail = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/admin/products/{HOODIE}"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    let admin_detail: ProductDetailResponse = test::read_body_json(admin_detail).await;
    assert_eq!(admin_detail.images.len(), 2);
    let admin_media = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(admin_media.status(), 200);

    // Reorder: second first.
    let reordered = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload(format!("{{\"ids\":[\"{}\",\"{}\"]}}", second.id, first.id))
            .to_request(),
    )
    .await;
    assert_eq!(reordered.status(), 200);
    let reordered: ProductMediaListResponse = test::read_body_json(reordered).await;
    assert_eq!(reordered.items[0].id, second.id);

    let bad_reorder = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload("{\"ids\":[]}")
            .to_request(),
    )
    .await;
    assert_eq!(bad_reorder.status(), 422);

    // Patch alt + cover.
    let patched = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", second.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload("{\"alt_text\":\"Back\",\"is_cover\":true}")
            .to_request(),
    )
    .await;
    assert_eq!(patched.status(), 200);
    let patched: ProductMediaResponse = test::read_body_json(patched).await;
    assert!(patched.is_cover);
    assert_eq!(patched.alt_text.as_deref(), Some("Back"));

    let cleared = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", second.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload("{\"alt_text\":null}")
            .to_request(),
    )
    .await;
    let cleared: ProductMediaResponse = test::read_body_json(cleared).await;
    assert_eq!(cleared.alt_text, None);

    // Delete the cover; the remaining image becomes cover.
    let deleted = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", second.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(deleted.status(), 204);
    let gone =
        test::call_service(&app, test::TestRequest::get().uri(&second.url).to_request()).await;
    assert_eq!(gone.status(), 404);
    let remaining = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{HOODIE}/media"))
            .to_request(),
    )
    .await;
    let remaining: ProductMediaListResponse = test::read_body_json(remaining).await;
    assert_eq!(remaining.items.len(), 1);
    assert!(remaining.items[0].is_cover);

    let missing_delete = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", second.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(missing_delete.status(), 404);

    // Deleting the product removes its image files.
    let deleted = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/products/{HOODIE}"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(deleted.status(), 204);
    let gone =
        test::call_service(&app, test::TestRequest::get().uri(&first.url).to_request()).await;
    assert_eq!(gone.status(), 404);
    assert_eq!(std::fs::read_dir(&dir).map_or(0, Iterator::count), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[actix_web::test]
async fn media_upload_validation_errors() {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    }
    let catalog = exclusive_seeded_catalog().await;
    let dir = temp_media_dir("errors");
    let app = test::init_service(
        App::new()
            .app_data(web::PayloadConfig::new(6 * 1024 * 1024))
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(dir.clone()),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;

    // Not multipart.
    let resp = test::call_service(
        &app,
        test::TestRequest::post()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .insert_header(("Content-Type", "application/json"))
            .set_payload("{}")
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 422);

    // Malformed multipart.
    let resp = test::call_service(
        &app,
        upload_request!(HOODIE, b"--rustashop\r\noops".to_vec()),
    )
    .await;
    assert_eq!(resp.status(), 422);

    // Missing file field.
    let body = multipart(&[("alt_text", None, b"x")], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Empty file.
    let body = multipart(&[("file", Some("e.png"), b"")], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Unsupported type (SVG is rejected).
    let body = multipart(
        &[(
            "file",
            Some("x.svg"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        )],
        "rustashop",
    );
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Too large.
    let mut big = PNG.to_vec();
    big.resize(5 * 1024 * 1024 + 1, 0);
    let body = multipart(&[("file", Some("big.png"), &big)], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Alt text too long.
    let long = "x".repeat(300);
    let body = multipart(
        &[
            ("file", Some("a.png"), PNG),
            ("alt_text", None, long.as_bytes()),
        ],
        "rustashop",
    );
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Unknown product.
    let body = multipart(
        &[("file", Some("a.png"), PNG), ("is_cover", None, b"true")],
        "rustashop",
    );
    let resp = test::call_service(&app, upload_request!(MISSING, body)).await;
    assert_eq!(resp.status(), 404);

    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{MISSING}/media"))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 404);
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/products/not-a-uuid/media")
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 422);
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/media/{MISSING}"))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 404);

    // Invalid patch bodies.
    for (uri, payload, expected) in [
        (
            format!("/v1/admin/products/{HOODIE}/media/{MISSING}"),
            "not json",
            422,
        ),
        (
            format!("/v1/admin/products/{HOODIE}/media/{MISSING}"),
            "{\"alt_text\":\"x\"}",
            404,
        ),
        (
            format!("/v1/admin/products/{HOODIE}/media"),
            "not json",
            422,
        ),
        (
            format!("/v1/admin/products/{MISSING}/media"),
            "{\"ids\":[]}",
            404,
        ),
    ] {
        let resp = test::call_service(
            &app,
            test::TestRequest::patch()
                .uri(&uri)
                .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_payload(payload)
                .to_request(),
        )
        .await;
        assert_eq!(resp.status(), expected, "{uri} {payload}");
    }
    let long = "y".repeat(300);
    let resp = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{MISSING}"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload(format!("{{\"alt_text\":\"{long}\"}}"))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 422);

    // Unauthenticated admin media routes.
    for req in [
        test::TestRequest::get().uri(&format!("/v1/admin/products/{HOODIE}/media")),
        test::TestRequest::patch().uri(&format!("/v1/admin/products/{HOODIE}/media")),
        test::TestRequest::patch().uri(&format!("/v1/admin/products/{HOODIE}/media/{MISSING}")),
        test::TestRequest::delete().uri(&format!("/v1/admin/products/{HOODIE}/media/{MISSING}")),
    ] {
        let resp = test::call_service(&app, req.to_request()).await;
        assert_eq!(resp.status(), 401);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[actix_web::test]
async fn media_routes_without_catalog_return_500() {
    let dir = temp_media_dir("nocatalog");
    let app = test::init_service(
        App::new()
            .app_data(web::PayloadConfig::new(6 * 1024 * 1024))
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(dir),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;
    for req in [
        test::TestRequest::get().uri(&format!("/v1/products/{HOODIE}/media")),
        test::TestRequest::get().uri(&format!("/v1/media/{HOODIE}")),
        test::TestRequest::get()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}"))),
    ] {
        let resp = test::call_service(&app, req.to_request()).await;
        assert_eq!(resp.status(), 500);
    }
}

#[actix_web::test]
async fn media_more_error_branches_and_missing_files() {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    }
    let catalog = exclusive_seeded_catalog().await;
    let dir = temp_media_dir("more");
    let app = test::init_service(
        App::new()
            .app_data(web::PayloadConfig::new(6 * 1024 * 1024))
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog.clone()),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(dir.clone()),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;

    // Body larger than the upload limit plus multipart framing.
    let mut huge = PNG.to_vec();
    huge.resize(5 * 1024 * 1024 + 70 * 1024, 0);
    let body = multipart(&[("file", Some("huge.png"), &huge)], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 422);

    // Invalid product id syntax on admin media routes.
    for req in [
        test::TestRequest::get().uri("/v1/admin/products/nope/media"),
        test::TestRequest::patch().uri("/v1/admin/products/nope/media"),
        test::TestRequest::patch().uri("/v1/admin/products/nope/media/nope"),
        test::TestRequest::delete().uri("/v1/admin/products/nope/media/nope"),
    ] {
        let resp = test::call_service(
            &app,
            req.insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .set_payload("{\"ids\":[]}")
                .to_request(),
        )
        .await;
        assert_eq!(resp.status(), 422);
    }
    let resp = test::call_service(
        &app,
        upload_request!(
            "nope",
            multipart(&[("file", Some("a.png"), PNG)], "rustashop")
        ),
    )
    .await;
    assert_eq!(resp.status(), 422);
    let resp = test::call_service(
        &app,
        test::TestRequest::get().uri("/v1/media/nope").to_request(),
    )
    .await;
    assert_eq!(resp.status(), 422);

    // Upload, then remove the file behind the row: serving returns 404.
    let body = multipart(
        &[("file", Some("a.png"), PNG), ("is_cover", None, b"yes")],
        "rustashop",
    );
    let created = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(created.status(), 201);
    let created: ProductMediaResponse = test::read_body_json(created).await;
    assert!(created.is_cover);
    for entry in std::fs::read_dir(&dir).expect("media dir") {
        std::fs::remove_file(entry.expect("entry").path()).expect("remove file");
    }
    let resp = test::call_service(
        &app,
        test::TestRequest::get().uri(&created.url).to_request(),
    )
    .await;
    assert_eq!(resp.status(), 404);

    // Media directory replaced by a file: reads fail with 500, uploads fail with 500.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.parent().expect("parent")).expect("parent");
    std::fs::write(&dir, b"not a dir").expect("file root");
    let resp = test::call_service(
        &app,
        test::TestRequest::get().uri(&created.url).to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let body = multipart(&[("file", Some("b.png"), PNG)], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 500);
    let _ = std::fs::remove_file(&dir);

    // Database failures map to 500.
    let broken = catalog.clone();
    #[cfg(feature = "persist-sqlx")]
    {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect(&std::env::var("DATABASE_URL").expect("url"))
            .await
            .expect("connect");
        sqlx::query("DROP TABLE product_media")
            .execute(&pool)
            .await
            .expect("drop media table");
    }
    #[cfg(feature = "persist-seaorm")]
    {
        use sea_orm::ConnectionTrait;
        let db = sea_orm::Database::connect(&std::env::var("DATABASE_URL").expect("url"))
            .await
            .expect("connect");
        db.execute_unprepared("DROP TABLE product_media")
            .await
            .expect("drop media table");
    }
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(broken),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(temp_media_dir("broken")),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{HOODIE}/media"))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let resp = test::call_service(
        &app,
        test::TestRequest::get().uri(&created.url).to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let resp = test::call_service(
        &app,
        test::TestRequest::get().uri("/v1/products").to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/products/{HOODIE}"))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/v1/admin/products")
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let resp = test::call_service(
        &app,
        test::TestRequest::get()
            .uri(&format!("/v1/admin/products/{HOODIE}"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 500);
    let body = multipart(&[("file", Some("c.png"), PNG)], "rustashop");
    let resp = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(resp.status(), 500);
}

#[actix_web::test]
async fn media_admin_auth_cache_and_unsafe_params() {
    if std::env::var("DATABASE_URL").is_err() {
        eprintln!("skip: DATABASE_URL is not set");
        return;
    }
    let catalog = exclusive_seeded_catalog().await;
    let dir = temp_media_dir("auth");
    let app = test::init_service(
        App::new()
            .app_data(web::PayloadConfig::new(6 * 1024 * 1024))
            .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                catalog: Some(catalog.clone()),
                catalog_cache: Some(rustashop_api::catalog_cache::CatalogCache::with_ttl(None)),
                admin_auth: AdminAuthConfig::from_token(ADMIN_TOKEN),
                media_store: MediaStore::new(dir.clone()),
                ..CommerceFrontConfig::test_default()
            })))
            .configure(routes),
    )
    .await;

    // Admin media routes reject missing bearer tokens.
    let body = multipart(&[("file", Some("a.png"), PNG)], "rustashop");
    for req in [
        test::TestRequest::post()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Content-Type", "multipart/form-data; boundary=rustashop"))
            .set_payload(body.clone()),
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .set_payload("{\"ids\":[]}"),
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{MISSING}"))
            .set_payload("{}"),
        test::TestRequest::delete().uri(&format!("/v1/admin/products/{HOODIE}/media/{MISSING}")),
    ] {
        let resp = test::call_service(&app, req.to_request()).await;
        assert_eq!(resp.status(), 401);
    }

    // Upload, patch, reorder and delete with a catalog cache configured.
    let created = test::call_service(&app, upload_request!(HOODIE, body)).await;
    assert_eq!(created.status(), 201);
    let created: ProductMediaResponse = test::read_body_json(created).await;
    let resp = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", created.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload("{\"alt_text\":\"Front\"}")
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 200);
    let resp = test::call_service(
        &app,
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media"))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .set_payload(format!("{{\"ids\":[\"{}\"]}}", created.id))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 200);

    // Path parameters containing a NUL byte are rejected before hitting storage.
    let nul = "%00";
    for uri in [
        format!("/v1/products/{nul}/media"),
        format!("/v1/media/{nul}"),
    ] {
        let resp = test::call_service(&app, test::TestRequest::get().uri(&uri).to_request()).await;
        assert!(resp.status().is_client_error(), "{}", resp.status());
    }
    for req in [
        test::TestRequest::post()
            .uri(&format!("/v1/admin/products/{nul}/media"))
            .insert_header(("Content-Type", "multipart/form-data; boundary=rustashop"))
            .set_payload(multipart(&[("file", Some("a.png"), PNG)], "rustashop")),
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{nul}/media"))
            .set_payload("{\"ids\":[]}"),
        test::TestRequest::delete().uri(&format!("/v1/admin/products/{nul}/media/{MISSING}")),
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{nul}"))
            .set_payload("{}"),
        test::TestRequest::delete().uri(&format!("/v1/admin/products/{HOODIE}/media/{nul}")),
        test::TestRequest::patch()
            .uri(&format!("/v1/admin/products/{nul}/media/{MISSING}"))
            .set_payload("{}"),
    ] {
        let resp = test::call_service(
            &app,
            req.insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
                .to_request(),
        )
        .await;
        assert!(resp.status().is_client_error(), "{}", resp.status());
    }

    let resp = test::call_service(
        &app,
        test::TestRequest::delete()
            .uri(&format!("/v1/admin/products/{HOODIE}/media/{}", created.id))
            .insert_header(("Authorization", format!("Bearer {ADMIN_TOKEN}")))
            .to_request(),
    )
    .await;
    assert_eq!(resp.status(), 204);
    let _ = std::fs::remove_dir_all(&dir);
}
