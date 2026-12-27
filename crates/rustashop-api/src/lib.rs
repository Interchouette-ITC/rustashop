//! Actix-web API surface.

mod admin_auth;
mod admin_orders;
mod admin_prefix;
mod admin_products;
mod ai_tools;
mod async_firewall;
mod cart_ws;
mod cart_ws_session;
mod carts;
pub mod catalog_cache;
mod categories;
mod checkout;
mod error;
mod health;
mod http_front;
mod install_env;
mod install_fs;
mod install_routes;
mod listen_app;
mod media;
mod model_providers;
mod openapi;
pub mod order_mail;
mod order_ws;
mod products;
pub mod public_rate_limit;
mod realtime;
mod request_param;
mod request_validate;
mod sandbox_autonomous;
mod sandbox_jobs;
pub mod sandbox_messenger;
mod sandbox_realtime;
mod sandbox_ws;
mod session_http;
mod shop_mode;
#[cfg(feature = "shop-universal")]
mod shop_universal;
mod webmcp;

use actix_web::web;

pub use admin_auth::{ADMIN_TOKEN_ENV, ADMIN_TOKEN_ENV_ALT, AdminAuthConfig};
pub use admin_orders::{
    OrderListResponse, PatchOrderStatusRequest, list_admin_orders, patch_admin_order,
};
pub use admin_prefix::{
    ADMIN_API_PREFIX_ENV, AdminApiPrefix, DEFAULT_ADMIN_API_PREFIX, configure_admin_routes,
};
pub use admin_products::{
    CategoryListResponse, CategoryResponse, CreateAdminCategoryRequest, PatchAdminCategoryRequest,
    create_admin_category, create_admin_product, create_admin_variant, delete_admin_category,
    delete_admin_product, delete_admin_variant, get_admin_product, list_admin_categories,
    list_admin_products, patch_admin_category, patch_admin_product, patch_admin_variant,
    put_admin_category, put_admin_product, put_admin_variant,
};
pub use ai_tools::{AiToolResponse, list_ai_tools, list_shop_ai_tools};
pub use carts::{
    CartLineResponse, CartResponse, MoneyResponse, add_cart_line, create_cart, delete_cart_line,
    get_cart, update_cart_line,
};
pub use categories::{
    CategoryTreeNodeResponse, CategoryTreeResponse, list_categories, list_category_products,
};
pub use checkout::{OrderLineResponse, OrderResponse, place_order};
pub use health::{HealthResponse, health_json_body, healthz};
pub use http_front::{
    CommerceFrontConfig, commerce_http_kernel, configure_serenade_front, serenade_dispatch,
};
pub use install_env::{
    DATABASE_URL_ENV, DatabaseConnectionParams, InstallEnvError, InstallWriteOptions,
    InstallWriteResult, compose_database_url, probe_database_url, run_install_write,
    validate_database_url,
};
pub use install_fs::{
    INSTALL_DIR_NAME, INSTALL_OFF_DIR_NAME, ROOT_ENV, install_artefacts_present, shop_root,
};
pub use listen_app::{BoundCommerce, CommerceListenData, bind_commerce_server, commerce_app};
pub use media::{
    MediaStore, ProductMediaListResponse, ProductMediaResponse,
    media_dir_from_env as media_store_dir_from_env,
};
pub use model_providers::{
    AiCredentialSource, AiProviderCatalogItem, AiProviderStatus, AiProviderTestRequest,
    AiProviderTestResponse, AiProvidersCatalogResponse, AiProvidersStatusResponse,
    list_ai_providers, list_ai_providers_catalog, test_ai_provider,
};
#[cfg(feature = "openapi-ui")]
pub use openapi::configure_openapi_ui;
pub use openapi::{ApiDoc, openapi_json, published_openapi};
pub use products::{
    ProductDetailResponse, ProductListResponse, ProductResponse, ProductVariantResponse,
    get_product, list_products,
};
pub use realtime::{CartHub, CartRealtimeEvent, OrderHub, OrderRealtimeEvent};
pub use sandbox_autonomous::{CommitSandboxJobResponse, commit_sandbox_job, discard_sandbox_job};
pub use sandbox_jobs::{
    CreateSandboxJobRequest, SandboxAuditRecord, SandboxJobRegistry, SandboxJobResponse,
    SandboxJobStatus, SandboxProposalResponse, create_sandbox_job, get_sandbox_job,
    list_sandbox_audit,
};
pub use sandbox_realtime::SandboxJobHub;
pub use shop_mode::{SHOP_MODE_ENV, ShopMode, shop_mode_from_env};
#[cfg(feature = "shop-universal")]
pub use shop_universal::{
    SHOP_DIST_ENV, ShopUniversalState, configure_shop_universal, shop_asset, shop_dist_dir,
};
pub use webmcp::{
    WEBMCP_JS_PATH, WEBMCP_TOOLS_PATH, WebMcpToolResponse, list_webmcp_tools, webmcp_js_response,
    webmcp_tools_response,
};

/// Default bind address when `RUSTASHOP_BIND` is unset.
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Environment variable for the API listen address.
pub const BIND_ENV: &str = "RUSTASHOP_BIND";

/// Returns the bind address from `RUSTASHOP_BIND` or [`DEFAULT_BIND`].
#[must_use]
pub fn bind_address() -> String {
    std::env::var(BIND_ENV).unwrap_or_else(|_| DEFAULT_BIND.to_owned())
}

/// Registers HTTP routes on `cfg` (admin prefix from env / local default).
pub fn routes(cfg: &mut web::ServiceConfig) {
    configure_app(cfg, &AdminApiPrefix::from_env());
}

/// Registers Actix extras used by integration tests (`OpenAPI` explorers + install static).
///
/// Production listen mounts explorers inside [`commerce_app`] when feature `openapi-ui`
/// is enabled. JSON commerce routes use [`configure_serenade_front`].
pub fn configure_routes(cfg: &mut web::ServiceConfig) {
    #[cfg(feature = "openapi-ui")]
    configure_openapi_ui(cfg, None);
    install_routes::configure_install_from_env(cfg);
}

/// Registers Serenade front routes then test-only Actix extras (integration tests).
pub fn configure_app(cfg: &mut web::ServiceConfig, admin_prefix: &AdminApiPrefix) {
    configure_serenade_front(cfg, admin_prefix.as_str());
    configure_routes(cfg);
}

#[cfg(test)]
mod bind_tests {
    use super::{BIND_ENV, DEFAULT_BIND, bind_address};
    use std::sync::Mutex;

    static BIND_ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn bind_address_defaults_when_unset() {
        let _guard = BIND_ENV_LOCK.lock().expect("bind env lock");
        unsafe {
            std::env::remove_var(BIND_ENV);
        }
        assert_eq!(bind_address(), DEFAULT_BIND);
    }

    #[test]
    fn bind_address_reads_env_override() {
        let _guard = BIND_ENV_LOCK.lock().expect("bind env lock");
        unsafe {
            std::env::set_var(BIND_ENV, "127.0.0.1:18080");
        }
        assert_eq!(bind_address(), "127.0.0.1:18080");
        unsafe {
            std::env::remove_var(BIND_ENV);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{App, test};

    #[actix_web::test]
    async fn healthz_returns_ok_json() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(
                    CommerceFrontConfig::test_default(),
                )))
                .configure(routes),
        )
        .await;
        let req = test::TestRequest::get().uri("/healthz").to_request();
        let resp = test::call_service(&app, req).await;

        assert!(resp.status().is_success());

        let body: HealthResponse = test::read_body_json(resp).await;
        assert_eq!(body.status, "ok");
        assert_eq!(body.kernel, rustashop::kernel_status());
        insta::assert_json_snapshot!("healthz_body", body);
    }

    #[actix_web::test]
    async fn listen_app_serves_healthz_via_default_service() {
        let app = test::init_service(serenade_http_actix::app(web::Data::new(
            commerce_http_kernel(CommerceFrontConfig::test_default()),
        )))
        .await;
        let req = test::TestRequest::get().uri("/healthz").to_request();
        let resp = test::call_service(&app, req).await;
        assert!(resp.status().is_success());
        let body: HealthResponse = test::read_body_json(resp).await;
        assert_eq!(body.status, "ok");
    }

    #[actix_web::test]
    async fn listen_app_serves_openapi_json() {
        let app = test::init_service(serenade_http_actix::app(web::Data::new(
            commerce_http_kernel(CommerceFrontConfig::test_default()),
        )))
        .await;
        let req = test::TestRequest::get().uri("/openapi.json").to_request();
        let resp = test::call_service(&app, req).await;
        assert!(resp.status().is_success());
        let body: serde_json::Value = test::read_body_json(resp).await;
        assert!(
            body.get("paths")
                .and_then(|p| p.get("/v1/products"))
                .is_some()
        );
    }

    #[cfg(feature = "openapi-ui")]
    #[actix_web::test]
    async fn openapi_ui_explorers_serve_html() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(
                    CommerceFrontConfig::test_default(),
                )))
                .configure(routes),
        )
        .await;
        for uri in ["/swagger-ui/", "/redoc", "/rapidoc", "/scalar"] {
            let req = test::TestRequest::get().uri(uri).to_request();
            let resp = test::call_service(&app, req).await;
            assert!(resp.status().is_success(), "{uri} status={}", resp.status());
        }
    }

    #[cfg(all(feature = "openapi-ui", feature = "persist-sqlx"))]
    #[actix_web::test]
    async fn commerce_app_serves_openapi_ui_and_json() {
        let Ok(database_url) = std::env::var("DATABASE_URL") else {
            eprintln!("skip: DATABASE_URL is not set");
            return;
        };
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("connect");
        let catalog = rustashop_persist::CatalogRepository::new(pool);
        let kernel = commerce_http_kernel(CommerceFrontConfig::test_default());
        let app = test::init_service(commerce_app(CommerceListenData {
            kernel: web::Data::new(kernel),
            cart_hub: web::Data::new(CartHub::new()),
            order_hub: web::Data::new(OrderHub::new()),
            catalog: web::Data::new(catalog),
            sandbox_hub: web::Data::new(SandboxJobHub::new()),
            admin_auth: web::Data::new(AdminAuthConfig::from_token("")),
            admin_prefix: DEFAULT_ADMIN_API_PREFIX.to_owned(),
            #[cfg(feature = "shop-universal")]
            shop_universal: None,
        }))
        .await;
        for uri in [
            "/swagger-ui/",
            "/redoc",
            "/rapidoc",
            "/scalar",
            "/openapi.json",
        ] {
            let req = test::TestRequest::get().uri(uri).to_request();
            let resp = test::call_service(&app, req).await;
            assert!(resp.status().is_success(), "{uri} status={}", resp.status());
        }
    }

    #[actix_web::test]
    async fn openapi_json_lists_product_paths() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(
                    CommerceFrontConfig::test_default(),
                )))
                .configure(routes),
        )
        .await;
        let req = test::TestRequest::get().uri("/openapi.json").to_request();
        let resp = test::call_service(&app, req).await;
        assert!(resp.status().is_success());
        let body: serde_json::Value = test::read_body_json(resp).await;
        let paths = body.get("paths").expect("paths");
        assert!(paths.get("/v1/products").is_some());
        assert!(paths.get("/v1/carts").is_some());
        assert!(paths.get("/v1/checkout").is_some());
        assert!(paths.get("/v1/{admin_api_prefix}/orders").is_some());
        assert!(paths.get("/v1/{admin_api_prefix}/products").is_some());
        assert!(paths.get("/healthz").is_some());
    }

    #[actix_web::test]
    async fn admin_routes_respect_custom_prefix() {
        let prefix = AdminApiPrefix::parse("bk-test1").expect("prefix");
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                    admin_auth: AdminAuthConfig::from_token("tok"),
                    admin_prefix: prefix.as_str().to_owned(),
                    ..CommerceFrontConfig::test_default()
                })))
                .configure(|cfg| configure_app(cfg, &prefix)),
        )
        .await;

        let legacy = test::TestRequest::get()
            .uri("/v1/admin/products")
            .insert_header(("Authorization", "Bearer tok"))
            .to_request();
        let legacy_resp = test::call_service(&app, legacy).await;
        assert_eq!(legacy_resp.status(), 404);

        let custom = test::TestRequest::get()
            .uri("/v1/bk-test1/products")
            .insert_header(("Authorization", "Bearer tok"))
            .to_request();
        let custom_resp = test::call_service(&app, custom).await;
        // No catalog => handler may 500; route must match (not 404).
        assert_ne!(custom_resp.status(), 404);
    }

    #[actix_web::test]
    async fn install_absent_without_dist() {
        let dir = std::env::temp_dir().join(format!("rs-no-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                    install_root: Some(dir.clone()),
                    ..CommerceFrontConfig::test_default()
                })))
                .configure(|cfg| {
                    install_routes::configure_install(cfg, &dir);
                    configure_serenade_front(cfg, DEFAULT_ADMIN_API_PREFIX);
                }),
        )
        .await;
        let req = test::TestRequest::get()
            .uri("/install/api/status")
            .to_request();
        let resp = test::call_service(&app, req).await;
        assert_eq!(resp.status(), 404);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[actix_web::test]
    async fn install_status_when_dist_present() {
        let dir = std::env::temp_dir().join(format!("rs-yes-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let index = dir.join("install/dist/index.html");
        std::fs::create_dir_all(index.parent().unwrap()).expect("mkdir");
        std::fs::write(&index, "<!doctype html><title>i</title>").expect("write");
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(commerce_http_kernel(CommerceFrontConfig {
                    install_root: Some(dir.clone()),
                    ..CommerceFrontConfig::test_default()
                })))
                .configure(|cfg| {
                    configure_serenade_front(cfg, DEFAULT_ADMIN_API_PREFIX);
                    install_routes::configure_install(cfg, &dir);
                }),
        )
        .await;
        let req = test::TestRequest::get()
            .uri("/install/api/status")
            .to_request();
        let resp = test::call_service(&app, req).await;
        assert!(resp.status().is_success());
        let body: serde_json::Value = test::read_body_json(resp).await;
        assert_eq!(body["available"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod domain_smoke {
    #[test]
    fn money_compiles_in_api_crate() {
        let currency = rustashop_domain::Currency::new("EUR").expect("EUR");
        let money = rustashop_domain::Money::new(2500, currency);
        assert_eq!(money.amount_minor, 2500);
        assert_eq!(money.currency.as_str(), "EUR");
    }
}
