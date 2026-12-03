//! Universal shop HTML + Trunk assets served from `rustashop-api`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use actix_files::NamedFile;
use actix_web::{HttpRequest, HttpResponse, web};
use rustashop_domain::ProductRepository;
use serenade_contracts::PageRequest;
use rustashop_persist::CatalogRepository;
use shop_serenade_html::{
    Money, Product, ProductDetail, ProductVariant, Site, cart_page, catalog_page, discover_page,
    initialize, product_page,
};
use tracing::{error, warn};

/// Env for Trunk `dist/` when serving Universal FO.
pub const SHOP_DIST_ENV: &str = "SERENADE_TRUNK_DIST_DIR";

/// Shared Universal front state.
#[derive(Clone)]
pub struct ShopUniversalState {
    /// Trunk output directory.
    pub dist: PathBuf,
    /// Asset + public URL site for Document render.
    pub site: Arc<Site>,
}

impl ShopUniversalState {
    /// Loads Trunk manifest from `dist` and initializes Leptos SSR once.
    ///
    /// # Errors
    ///
    /// Missing dist/manifest or invalid WASM bundle.
    pub fn from_dist(dist: PathBuf) -> anyhow::Result<Self> {
        let manifest_path = dist.join(serenade_view::TRUNK_ASSET_MANIFEST_FILE);
        let manifest = serenade_view::TrunkAssetManifest::read(&manifest_path)?;
        manifest.validate_output(&dist)?;
        initialize()?;
        let site = Site::from_manifest(&manifest)?;
        Ok(Self {
            dist,
            site: Arc::new(site),
        })
    }
}

/// Resolves Trunk dist from env or default `shops/serenade/dist` under shop root.
#[must_use]
pub fn shop_dist_dir(shop_root: &Path) -> PathBuf {
    std::env::var_os(SHOP_DIST_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| shop_root.join("shops/serenade/dist"))
}

fn html_ok(body: String) -> HttpResponse {
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(body)
}

fn html_err(err: impl std::fmt::Display) -> HttpResponse {
    error!("shop universal render failed: {err}");
    HttpResponse::InternalServerError().body("shop render failed")
}

/// `GET /` catalog HTML.
pub async fn shop_catalog(
    state: web::Data<ShopUniversalState>,
    catalog: web::Data<CatalogRepository>,
) -> HttpResponse {
    let page = PageRequest {
        limit: 100,
        offset: 0,
    };
    let items = match ProductRepository::list(catalog.get_ref(), page).await {
        Ok(items) => items,
        Err(err) => return html_err(err),
    };
    let products = items
        .into_iter()
        .filter(|product| product.enabled)
        .map(|product| Product {
            id: product.id,
            slug: product.slug,
            name: product.name,
            description: product.description,
            enabled: product.enabled,
        })
        .collect();
    match catalog_page(&state.site, products) {
        Ok(html) => html_ok(html),
        Err(err) => html_err(err),
    }
}

/// `GET /discover` HTML shell.
pub async fn shop_discover(state: web::Data<ShopUniversalState>) -> HttpResponse {
    match discover_page(&state.site) {
        Ok(html) => html_ok(html),
        Err(err) => html_err(err),
    }
}

/// `GET /cart` HTML shell.
pub async fn shop_cart(state: web::Data<ShopUniversalState>) -> HttpResponse {
    match cart_page(&state.site) {
        Ok(html) => html_ok(html),
        Err(err) => html_err(err),
    }
}

/// `GET /products/{id}` HTML.
pub async fn shop_product(
    state: web::Data<ShopUniversalState>,
    catalog: web::Data<CatalogRepository>,
    path: web::Path<String>,
) -> HttpResponse {
    let id = path.into_inner();
    let product = match ProductRepository::find_by_id(catalog.get_ref(), &id).await {
        Ok(Some(product)) => product,
        Ok(None) => return HttpResponse::NotFound().body("product not found"),
        Err(err) => return html_err(err),
    };
    let variants = match catalog.list_variants_for_product(&id).await {
        Ok(variants) => variants,
        Err(err) => return html_err(err),
    };
    let detail = ProductDetail {
        id: product.id,
        slug: product.slug,
        name: product.name,
        description: product.description,
        variants: variants
            .into_iter()
            .map(|variant| ProductVariant {
                id: variant.id,
                sku: variant.sku,
                name: variant.name,
                price: Money {
                    amount_minor: variant.price.amount_minor,
                    currency: variant.price.currency.as_str().to_owned(),
                },
                stock_quantity: variant.stock_quantity,
            })
            .collect(),
    };
    match product_page(&state.site, detail) {
        Ok(html) => html_ok(html),
        Err(err) => html_err(err),
    }
}

/// Serves a Trunk asset when the path is under `dist`.
pub async fn shop_asset(
    state: web::Data<ShopUniversalState>,
    req: HttpRequest,
) -> actix_web::Result<NamedFile> {
    let uri = req.path();
    let manifest_path = state.dist.join(serenade_view::TRUNK_ASSET_MANIFEST_FILE);
    let manifest = match serenade_view::TrunkAssetManifest::read(&manifest_path) {
        Ok(manifest) => manifest,
        Err(err) => {
            warn!("trunk manifest read failed: {err}");
            return Err(actix_web::error::ErrorNotFound("not found"));
        }
    };
    let path = manifest
        .resolve_output_file(&state.dist, uri)
        .map_err(|_| actix_web::error::ErrorNotFound("not found"))?;
    Ok(NamedFile::open(path)?)
}

/// Registers Universal FO HTML routes (call before default_service).
pub fn configure_shop_universal(cfg: &mut web::ServiceConfig) {
    cfg.route("/", web::get().to(shop_catalog))
        .route("/discover", web::get().to(shop_discover))
        .route("/discover/", web::get().to(shop_discover))
        .route("/cart", web::get().to(shop_cart))
        .route("/cart/", web::get().to(shop_cart))
        .route("/products/{id}", web::get().to(shop_product))
        .route("/products/{id}/", web::get().to(shop_product));
}
