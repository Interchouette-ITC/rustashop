//! Admin Commerce API client (Trunk `/api` proxy or absolute Actix base).

use gloo_net::http::Request;
use serde::{Deserialize, Serialize};

use crate::money::Money;

/// sessionStorage override for desktop / tip hosts (no trailing slash).
pub const API_BASE_STORAGE_KEY: &str = "rs.adminApiBase";

/// Browser / Trunk default (proxied to Actix).
pub const API_BASE_BROWSER: &str = "/api";
/// Desktop / non-http origin default (Actix on loopback).
pub const API_BASE_DESKTOP: &str = "http://127.0.0.1:8080";
/// Must match `RUSTASHOP_ADMIN_API_PREFIX` (Angular `environment.adminApiPrefix`).
const ADMIN_PREFIX: &str = "admin";

fn admin_url(path: &str) -> String {
    admin_url_with_base(&api_base(), path)
}

fn admin_url_with_base(base: &str, path: &str) -> String {
    format!("{}/v1/{ADMIN_PREFIX}/{path}", base.trim_end_matches('/'))
}

/// Resolves the Commerce API base: storage override, else `/api` on http(s), else loopback Actix.
#[must_use]
pub fn api_base() -> String {
    let (browser, desktop) = default_api_bases();
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(stored) = read_stored_api_base() {
            return stored;
        }
        if browser_http_origin() {
            return browser.to_owned();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = browser;
    desktop.to_owned()
}

/// Browser and desktop default bases (for docs / UI hints).
#[must_use]
pub const fn default_api_bases() -> (&'static str, &'static str) {
    (API_BASE_BROWSER, API_BASE_DESKTOP)
}

/// Persists an API base override (trimmed; empty clears).
pub fn save_api_base(raw: &str) {
    let trimmed = raw.trim().trim_end_matches('/').to_owned();
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = window_session_storage() {
        if trimmed.is_empty() {
            let _ = storage.remove_item(API_BASE_STORAGE_KEY);
        } else {
            let _ = storage.set_item(API_BASE_STORAGE_KEY, &trimmed);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = trimmed;
}

#[cfg(target_arch = "wasm32")]
fn read_stored_api_base() -> Option<String> {
    window_session_storage()
        .and_then(|s| s.get_item(API_BASE_STORAGE_KEY).ok().flatten())
        .map(|s| s.trim().trim_end_matches('/').to_owned())
        .filter(|s| !s.is_empty())
}

#[cfg(target_arch = "wasm32")]
fn browser_http_origin() -> bool {
    web_sys::window()
        .and_then(|w| w.location().protocol().ok())
        .is_some_and(|p| p == "http:" || p == "https:")
}

#[cfg(target_arch = "wasm32")]
fn window_session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

/// Order fulfillment statuses accepted by admin PATCH.
pub const ORDER_STATUSES: &[&str] = &["placed", "paid", "shipped", "cancelled"];

/// Order line from admin list/detail payloads.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct OrderLine {
    pub id: String,
    pub quantity: i32,
    pub unit_price: Money,
    pub line_total: Money,
}

/// Order row from `GET /v1/{admin}/orders`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Order {
    pub id: String,
    pub number: String,
    pub state: String,
    pub payment_status: String,
    pub currency: String,
    pub items_total: Money,
    pub total: Money,
    #[serde(default)]
    pub lines: Vec<OrderLine>,
}

/// Paginated order list.
#[derive(Clone, Debug, Deserialize)]
pub struct OrderListResponse {
    pub items: Vec<Order>,
}

#[derive(Serialize)]
struct PatchOrderBody<'a> {
    status: &'a str,
}

/// Category row from `GET /v1/{admin}/categories`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub parent_id: Option<String>,
    pub slug: String,
    pub name: String,
}

/// Paginated category list.
#[derive(Clone, Debug, Deserialize)]
pub struct CategoryListResponse {
    pub items: Vec<Category>,
}

/// Request body for creating a category.
#[derive(Clone, Debug, Serialize)]
pub struct CreateCategoryBody {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub parent_id: Option<String>,
}

/// Request body for updating or moving a category.
#[derive(Clone, Debug, Serialize)]
pub struct PatchCategoryBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub parent_id: Option<String>,
}

/// Variant row nested under product detail.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ProductVariant {
    pub id: String,
    pub product_id: String,
    pub sku: String,
    pub name: Option<String>,
    pub price: Money,
    pub stock_quantity: i32,
}

/// Product row from `GET /v1/{admin}/products`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Product {
    pub id: String,
    #[serde(default)]
    pub category_id: Option<String>,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub enabled: bool,
}

/// Product detail including variants from admin GET/POST/PATCH.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ProductDetail {
    pub id: String,
    #[serde(default)]
    pub category_id: Option<String>,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub variants: Vec<ProductVariant>,
}

impl From<ProductDetail> for Product {
    fn from(detail: ProductDetail) -> Self {
        Self {
            id: detail.id,
            category_id: detail.category_id,
            slug: detail.slug,
            name: detail.name,
            description: detail.description,
            enabled: detail.enabled,
        }
    }
}

/// Paginated product list.
#[derive(Clone, Debug, Deserialize)]
pub struct ProductListResponse {
    pub items: Vec<Product>,
}

/// Variant payload for product creation.
#[derive(Clone, Debug, Serialize)]
pub struct CreateVariantBody {
    pub sku: String,
    pub name: Option<String>,
    pub price_minor: i64,
    pub currency: String,
    pub stock_quantity: i32,
}

/// Body for `POST /v1/{admin}/products`.
#[derive(Clone, Debug, Serialize)]
pub struct CreateProductBody {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub description: Option<String>,
    pub category_id: Option<String>,
    pub enabled: bool,
    pub variants: Vec<CreateVariantBody>,
}

/// Variant upsert payload inside product PATCH.
#[derive(Clone, Debug, Serialize)]
pub struct UpsertVariantBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub sku: String,
    pub name: Option<String>,
    pub price_minor: i64,
    pub currency: String,
    pub stock_quantity: i32,
}

/// Body for `PATCH /v1/{admin}/products/{id}`.
#[derive(Clone, Debug, Serialize, Default)]
pub struct PatchProductBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[allow(clippy::option_option)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Option<String>>,
    #[allow(clippy::option_option)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<UpsertVariantBody>>,
}

#[derive(Deserialize)]
struct ApiErrorPayload {
    error: String,
}

async fn read_error(label: &str, resp: gloo_net::http::Response) -> String {
    let status = resp.status();
    if let Ok(payload) = resp.json::<ApiErrorPayload>().await
        && !payload.error.trim().is_empty()
    {
        return payload.error;
    }
    format!("{label} HTTP {status}")
}

/// Lists admin orders with bearer auth.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn list_orders(token: &str) -> Result<Vec<Order>, String> {
    let resp = Request::get(&admin_url("orders?limit=50"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("orders list", resp).await);
    }
    let body: OrderListResponse = resp.json().await.map_err(|e| e.to_string())?;
    Ok(body.items)
}

/// Updates order fulfillment status via admin `PATCH`.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn patch_order_status(
    token: &str,
    order_id: &str,
    status: &str,
) -> Result<Order, String> {
    let resp = Request::patch(&admin_url(&format!("orders/{order_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(&PatchOrderBody { status })
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("order patch", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Lists admin categories.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn list_categories(token: &str) -> Result<Vec<Category>, String> {
    let resp = Request::get(&admin_url("categories?limit=100"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("categories list", resp).await);
    }
    let body: CategoryListResponse = resp.json().await.map_err(|e| e.to_string())?;
    Ok(body.items)
}

/// Creates a category.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn create_category(token: &str, body: &CreateCategoryBody) -> Result<Category, String> {
    let resp = Request::post(&admin_url("categories"))
        .header("Authorization", &format!("Bearer {token}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("category create", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Updates or moves a category.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn patch_category(
    token: &str,
    category_id: &str,
    body: &PatchCategoryBody,
) -> Result<Category, String> {
    let resp = Request::patch(&admin_url(&format!("categories/{category_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("category update", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Deletes a category.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn delete_category(token: &str, category_id: &str) -> Result<(), String> {
    let resp = Request::delete(&admin_url(&format!("categories/{category_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("category delete", resp).await);
    }
    Ok(())
}

/// Lists admin products (includes disabled).
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn list_products(token: &str) -> Result<Vec<Product>, String> {
    let resp = Request::get(&admin_url("products?limit=100"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("products list", resp).await);
    }
    let body: ProductListResponse = resp.json().await.map_err(|e| e.to_string())?;
    Ok(body.items)
}

/// Loads one product with all variants.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn get_product(token: &str, product_id: &str) -> Result<ProductDetail, String> {
    let resp = Request::get(&admin_url(&format!("products/{product_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("product get", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Creates a product with initial variants.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn create_product(
    token: &str,
    body: &CreateProductBody,
) -> Result<ProductDetail, String> {
    let resp = Request::post(&admin_url("products"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("product create", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Updates product metadata and optional variants.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn patch_product(
    token: &str,
    product_id: &str,
    body: &PatchProductBody,
) -> Result<ProductDetail, String> {
    let resp = Request::patch(&admin_url(&format!("products/{product_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("product update", resp).await);
    }
    resp.json().await.map_err(|e| e.to_string())
}

/// Deletes a product.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn delete_product(token: &str, product_id: &str) -> Result<(), String> {
    let resp = Request::delete(&admin_url(&format!("products/{product_id}")))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("product delete", resp).await);
    }
    Ok(())
}

/// Deletes a variant from a product.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn delete_variant(token: &str, product_id: &str, variant_id: &str) -> Result<(), String> {
    let resp = Request::delete(&admin_url(&format!(
        "products/{product_id}/variants/{variant_id}"
    )))
    .header("Authorization", &format!("Bearer {token}"))
    .send()
    .await
    .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("variant delete", resp).await);
    }
    Ok(())
}

/// Product image metadata returned by media routes.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ProductMedia {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub alt_text: Option<String>,
    #[serde(default)]
    pub is_cover: bool,
}

#[derive(Debug, Deserialize)]
struct ProductMediaList {
    items: Vec<ProductMedia>,
}

/// Resolves an API-relative media path for image sources.
#[must_use]
pub fn media_src(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_owned();
    }
    format!("{}{path}", api_base().trim_end_matches('/'))
}

fn media_url(product_id: &str) -> String {
    admin_url(&format!("products/{product_id}/media"))
}

/// Lists images of a product.
///
/// # Errors
///
/// Returns a human-readable error when the request or JSON decode fails.
pub async fn list_product_media(token: &str, product_id: &str) -> Result<Vec<ProductMedia>, String> {
    let resp = Request::get(&media_url(product_id))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("media list", resp).await);
    }
    let list: ProductMediaList = resp.json().await.map_err(|e| e.to_string())?;
    Ok(list.items)
}

/// Uploads one image (multipart) with optional alt text.
///
/// # Errors
///
/// Returns a human-readable error when the form cannot be built or the upload fails.
pub async fn upload_product_media(
    token: &str,
    product_id: &str,
    file: &web_sys::File,
    alt_text: &str,
) -> Result<(), String> {
    let form = web_sys::FormData::new().map_err(|_| "FormData unavailable".to_owned())?;
    form.append_with_blob_and_filename("file", file, &file.name())
        .map_err(|_| "cannot attach file".to_owned())?;
    if !alt_text.trim().is_empty() {
        form.append_with_str("alt_text", alt_text.trim())
            .map_err(|_| "cannot attach alt text".to_owned())?;
    }
    let resp = Request::post(&media_url(product_id))
        .header("Authorization", &format!("Bearer {token}"))
        .body(form)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("media upload", resp).await);
    }
    Ok(())
}

/// Updates alt text (Some(None) clears) and/or cover flag.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn patch_product_media(
    token: &str,
    product_id: &str,
    media_id: &str,
    body: &serde_json::Value,
) -> Result<(), String> {
    let resp = Request::patch(&format!("{}/{media_id}", media_url(product_id)))
        .header("Authorization", &format!("Bearer {token}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("media update", resp).await);
    }
    Ok(())
}

/// Reorders images of a product.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn reorder_product_media(
    token: &str,
    product_id: &str,
    ids: &[String],
) -> Result<Vec<ProductMedia>, String> {
    let resp = Request::patch(&media_url(product_id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "ids": ids }))
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("media reorder", resp).await);
    }
    let list: ProductMediaList = resp.json().await.map_err(|e| e.to_string())?;
    Ok(list.items)
}

/// Deletes one image.
///
/// # Errors
///
/// Returns a human-readable error when the request fails.
pub async fn delete_product_media(
    token: &str,
    product_id: &str,
    media_id: &str,
) -> Result<(), String> {
    let resp = Request::delete(&format!("{}/{media_id}", media_url(product_id)))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(read_error("media delete", resp).await);
    }
    Ok(())
}

/// Reads the first file selected in the upload input, if any.
#[must_use]
pub fn selected_media_file() -> Option<web_sys::File> {
    use wasm_bindgen::JsCast;
    let input = web_sys::window()?
        .document()?
        .get_element_by_id("rs-media-file")?
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()?;
    input.files()?.get(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_url_uses_prefix() {
        assert_eq!(
            admin_url_with_base("/api", "orders"),
            "/api/v1/admin/orders"
        );
        assert_eq!(
            admin_url_with_base("http://127.0.0.1:8080", "orders/abc"),
            "http://127.0.0.1:8080/v1/admin/orders/abc"
        );
    }

    #[test]
    fn api_base_constants() {
        assert_eq!(default_api_bases(), ("/api", "http://127.0.0.1:8080"));
        assert_eq!(API_BASE_STORAGE_KEY, "rs.adminApiBase");
    }

    #[test]
    fn order_statuses_match_angular() {
        assert_eq!(ORDER_STATUSES, &["placed", "paid", "shipped", "cancelled"]);
    }

    #[test]
    fn order_deserializes_admin_payload() {
        let json = r#"{
            "id":"o1","number":"1001","state":"placed","payment_status":"pending",
            "currency":"EUR","items_total":{"amount_minor":1000,"currency":"EUR"},
            "total":{"amount_minor":1000,"currency":"EUR"},
            "lines":[{"id":"l1","quantity":1,
              "unit_price":{"amount_minor":1000,"currency":"EUR"},
              "line_total":{"amount_minor":1000,"currency":"EUR"}}]
        }"#;
        let order: Order = serde_json::from_str(json).unwrap();
        assert_eq!(order.number, "1001");
        assert_eq!(order.lines.len(), 1);
        assert_eq!(order.total.display(), "10.00 EUR");
    }

    #[test]
    fn product_deserializes_admin_payload() {
        let json = r#"{"id":"p1","slug":"mug","name":"Mug","enabled":true}"#;
        let product: Product = serde_json::from_str(json).unwrap();
        assert!(product.enabled);
        assert_eq!(product.slug, "mug");
    }
}

