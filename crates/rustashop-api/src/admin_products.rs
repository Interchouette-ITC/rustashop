//! Admin catalog CRUD (categories, products, variants) with bearer auth and `OpenAPI` paths.

use rustashop_domain::{
    Category, Currency, NewCategory, NewProduct, NewProductVariant, ProductRepository,
    UpdateCategory, UpdateProduct, UpdateProductVariant, UpsertProductVariant, category_slug,
    normalize_optional_text, product_slug, validate_category_name, validate_price,
    validate_product_name, validate_sku, validate_stock,
};
use rustashop_persist::CatalogRepository;
use serde::{Deserialize, Deserializer, Serialize};
#[allow(unused_imports)]
use serde_json::json;
use serenade_contracts::{PageRequest, PersistenceError};
use serenade_http::Response;
use utoipa::{IntoParams, ToSchema};

use crate::admin_auth::AdminAuthConfig;
use crate::carts::CartResponse;
use crate::catalog_cache::CatalogCache;
use crate::error::{ApiError, ErrorBody, api_error_json_response, json_response};
use crate::products::{
    ProductDetailResponse, ProductListResponse, ProductResponse, ProductVariantResponse,
};
use crate::realtime::{CartHub, CartRealtimeEvent};
use crate::request_param::{ensure_request_param, ensure_request_param_opt};

const DEFAULT_LIMIT: u32 = 20;
const MAX_LIMIT: u32 = 100;

/// Deserializes a JSON property where absent = `None`, `null` = `Some(None)`, value = `Some(Some(v))`.
#[allow(clippy::option_option)]
fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Query string for admin catalog list routes.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAdminProductsQuery {
    /// Maximum rows (capped).
    pub limit: Option<u32>,
    /// Rows to skip.
    pub offset: Option<u32>,
}

impl ListAdminProductsQuery {
    /// Parses `limit` / `offset` from a raw query string (`a=1&b=2`).
    #[must_use]
    pub fn from_query_string(query: Option<&str>) -> Self {
        let Some(query) = query.filter(|value| !value.is_empty()) else {
            return Self::default();
        };
        let mut limit = None;
        let mut offset = None;
        for pair in query.split('&') {
            let mut parts = pair.splitn(2, '=');
            let key = parts.next().unwrap_or("");
            if key.is_empty() {
                continue;
            }
            let value = parts.next().unwrap_or("");
            match key {
                "limit" => limit = value.parse().ok(),
                "offset" => offset = value.parse().ok(),
                _ => {}
            }
        }
        Self { limit, offset }
    }
}

/// Category JSON returned by admin category list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct CategoryResponse {
    /// Stable identifier.
    pub id: String,
    /// Optional parent category id.
    pub parent_id: Option<String>,
    /// URL slug.
    pub slug: String,
    /// Display name.
    pub name: String,
}

impl From<Category> for CategoryResponse {
    fn from(category: Category) -> Self {
        Self {
            id: category.id,
            parent_id: category.parent_id,
            slug: category.slug,
            name: category.name,
        }
    }
}

/// List payload for `GET /v1/{admin_api_prefix}/categories`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct CategoryListResponse {
    /// Page of categories.
    pub items: Vec<CategoryResponse>,
}

/// Body for `POST /v1/{admin_api_prefix}/categories`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[schema(example = json!({
    "name": "Home & Living",
    "slug": "home-living",
    "parent_id": null
}))]
pub struct CreateAdminCategoryRequest {
    /// Display name (required, non-empty).
    pub name: String,
    /// Optional URL slug (derived from `name` when omitted or blank).
    pub slug: Option<String>,
    /// Optional parent category UUID.
    pub parent_id: Option<String>,
}

impl CreateAdminCategoryRequest {
    fn try_into_domain(&self) -> Result<NewCategory, ApiError> {
        ensure_request_param(&self.name)?;
        ensure_request_param_opt(self.slug.as_deref())?;
        ensure_request_param_opt(self.parent_id.as_deref())?;
        NewCategory::try_new(self.parent_id.as_deref(), self.slug.as_deref(), &self.name)
            .map_err(|error| ApiError::from_domain(&error))
    }
}

/// Body for `PUT/PATCH /v1/{admin_api_prefix}/categories/{id}`.
#[derive(Debug, Default, Clone, Deserialize, ToSchema)]
#[schema(example = json!({"name": "Kitchenware", "parent_id": null}))]
pub struct PatchAdminCategoryRequest {
    /// Updated display name.
    pub name: Option<String>,
    /// Updated URL slug (normalized).
    pub slug: Option<String>,
    /// Updated parent category UUID (`null` moves to root).
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub parent_id: Option<Option<String>>,
}

impl PatchAdminCategoryRequest {
    fn try_into_domain(&self) -> Result<UpdateCategory, ApiError> {
        let name = match &self.name {
            None => None,
            Some(raw) => {
                ensure_request_param(raw)?;
                Some(validate_category_name(raw).map_err(|err| ApiError::from_domain(&err))?)
            }
        };
        let slug = match &self.slug {
            None => None,
            Some(raw) => {
                ensure_request_param(raw)?;
                Some(category_slug(raw).map_err(|err| ApiError::from_domain(&err))?)
            }
        };
        let parent_id = match &self.parent_id {
            None => None,
            Some(value) => {
                ensure_request_param_opt(value.as_deref())?;
                Some(normalize_optional_text(value.as_deref()))
            }
        };
        Ok(UpdateCategory {
            parent_id,
            slug,
            name,
        })
    }
}

/// Variant payload for product or variant creation.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[schema(example = json!({
    "sku": "MUG-RED",
    "name": "Red",
    "price_minor": 1499,
    "currency": "EUR",
    "stock_quantity": 25
}))]
pub struct CreateAdminVariantRequest {
    /// Unique stock-keeping unit.
    pub sku: String,
    /// Optional variant label.
    pub name: Option<String>,
    /// Unit price in integer minor units (must be >= 0).
    pub price_minor: i64,
    /// Three-letter ISO currency code (for example `EUR`).
    pub currency: String,
    /// Available stock quantity (must be >= 0).
    pub stock_quantity: i32,
}

impl CreateAdminVariantRequest {
    fn try_into_domain(&self) -> Result<NewProductVariant, ApiError> {
        NewProductVariant::try_new(
            &self.sku,
            self.name.as_deref(),
            self.price_minor,
            &self.currency,
            self.stock_quantity,
        )
        .map_err(|error| ApiError::from_domain(&error))
    }
}

/// Body for `POST /v1/{admin_api_prefix}/products`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[schema(example = json!({
    "name": "Ceramic Mug",
    "slug": "ceramic-mug",
    "description": "Stoneware mug, 350ml",
    "category_id": null,
    "enabled": true,
    "variants": [
        {
            "sku": "MUG-RED",
            "name": "Red",
            "price_minor": 1499,
            "currency": "EUR",
            "stock_quantity": 25
        }
    ]
}))]
pub struct CreateAdminProductRequest {
    /// Display name (required, non-empty).
    pub name: String,
    /// Optional slug (derived from `name` when omitted or blank).
    pub slug: Option<String>,
    /// Optional long description.
    pub description: Option<String>,
    /// Optional category UUID.
    pub category_id: Option<String>,
    /// Whether the product is offered on the storefront (defaults to `true`).
    pub enabled: Option<bool>,
    /// Initial purchasable variants (at least one required).
    pub variants: Vec<CreateAdminVariantRequest>,
}

impl CreateAdminProductRequest {
    fn try_into_domain(&self) -> Result<NewProduct, ApiError> {
        let mut variants = Vec::with_capacity(self.variants.len());
        for variant in &self.variants {
            variants.push(variant.try_into_domain()?);
        }
        NewProduct::try_new(
            self.category_id.as_deref(),
            self.slug.as_deref(),
            &self.name,
            self.description.as_deref(),
            self.enabled.unwrap_or(true),
            variants,
        )
        .map_err(|error| ApiError::from_domain(&error))
    }
}

/// Body for `PUT/PATCH /v1/{admin_api_prefix}/products/{id}/variants/{variant_id}`.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[schema(example = json!({
    "price_minor": 1599,
    "stock_quantity": 18
}))]
pub struct UpdateAdminVariantRequest {
    /// Updated SKU when provided.
    pub sku: Option<String>,
    /// Updated variant label (`null` clears).
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub name: Option<Option<String>>,
    /// Updated unit price in minor units (>= 0).
    pub price_minor: Option<i64>,
    /// Updated three-letter ISO currency code.
    pub currency: Option<String>,
    /// Updated stock quantity (>= 0).
    pub stock_quantity: Option<i32>,
}

impl UpdateAdminVariantRequest {
    fn try_into_domain(&self) -> Result<UpdateProductVariant, ApiError> {
        let sku = match &self.sku {
            None => None,
            Some(raw) => Some(validate_sku(raw).map_err(|err| ApiError::from_domain(&err))?),
        };
        let name = self
            .name
            .as_ref()
            .map(|value| normalize_optional_text(value.as_deref()));
        let currency = match &self.currency {
            None => None,
            Some(raw) => Some(Currency::new(raw).map_err(|err| ApiError::from_domain(&err))?),
        };
        if let Some(price_minor) = self.price_minor {
            let check_currency = currency.as_ref().map_or("EUR", Currency::as_str);
            validate_price(price_minor, check_currency)
                .map_err(|err| ApiError::from_domain(&err))?;
        }
        let stock_quantity = match self.stock_quantity {
            None => None,
            Some(qty) => Some(validate_stock(qty).map_err(|err| ApiError::from_domain(&err))?),
        };
        Ok(UpdateProductVariant {
            sku,
            name,
            price_minor: self.price_minor,
            currency,
            stock_quantity,
        })
    }
}

/// Variant upsert item inside a product `PUT/PATCH` request.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpsertAdminVariantRequest {
    /// Existing variant id to update; omit to create a new variant on the product.
    pub id: Option<String>,
    /// Variant SKU (required when creating).
    pub sku: Option<String>,
    /// Optional variant label (`null` clears on update).
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub name: Option<Option<String>>,
    /// Unit price in minor units (required when creating; >= 0).
    pub price_minor: Option<i64>,
    /// Three-letter ISO currency code (required when creating).
    pub currency: Option<String>,
    /// Stock quantity (defaults to 0 when creating; >= 0).
    pub stock_quantity: Option<i32>,
}

impl UpsertAdminVariantRequest {
    fn try_into_domain(&self) -> Result<UpsertProductVariant, ApiError> {
        if let Some(id) = self.id.as_deref().filter(|value| !value.trim().is_empty()) {
            ensure_request_param(id)?;
            let patch = UpdateAdminVariantRequest {
                sku: self.sku.clone(),
                name: self.name.clone(),
                price_minor: self.price_minor,
                currency: self.currency.clone(),
                stock_quantity: self.stock_quantity,
            }
            .try_into_domain()?;
            Ok(UpsertProductVariant::Update {
                id: id.trim().to_owned(),
                patch,
            })
        } else {
            let sku = self
                .sku
                .as_deref()
                .ok_or_else(|| ApiError::Unprocessable("sku is required for new variant".into()))?;
            let price_minor = self.price_minor.ok_or_else(|| {
                ApiError::Unprocessable("price_minor is required for new variant".into())
            })?;
            let currency = self.currency.as_deref().ok_or_else(|| {
                ApiError::Unprocessable("currency is required for new variant".into())
            })?;
            let name = self.name.as_ref().and_then(|value| value.as_deref());
            let variant = NewProductVariant::try_new(
                sku,
                name,
                price_minor,
                currency,
                self.stock_quantity.unwrap_or(0),
            )
            .map_err(|err| ApiError::from_domain(&err))?;
            Ok(UpsertProductVariant::Create(variant))
        }
    }
}

/// Body for `PUT/PATCH /v1/{admin_api_prefix}/products/{id}`.
///
/// Backward-compatible with `{"enabled": false}`. When `variants` is present,
/// items with `id` update existing variants and items without `id` create new ones;
/// omitted variants are preserved.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(example = json!({"enabled": false}))]
pub struct PatchAdminProductRequest {
    /// Updated display name.
    pub name: Option<String>,
    /// Updated URL slug (normalized).
    pub slug: Option<String>,
    /// Updated description (`null` clears).
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub description: Option<Option<String>>,
    /// Updated category UUID (`null` clears).
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_double_option")]
    #[schema(value_type = Option<String>, nullable = true)]
    pub category_id: Option<Option<String>>,
    /// Whether the product is offered on the storefront.
    #[schema(example = false)]
    pub enabled: Option<bool>,
    /// Optional variant updates/creates.
    pub variants: Option<Vec<UpsertAdminVariantRequest>>,
}

impl PatchAdminProductRequest {
    fn try_into_domain(&self) -> Result<UpdateProduct, ApiError> {
        let name = match &self.name {
            None => None,
            Some(raw) => {
                Some(validate_product_name(raw).map_err(|err| ApiError::from_domain(&err))?)
            }
        };
        let slug = match &self.slug {
            None => None,
            Some(raw) => Some(product_slug(raw).map_err(|err| ApiError::from_domain(&err))?),
        };
        let description = self
            .description
            .as_ref()
            .map(|value| normalize_optional_text(value.as_deref()));
        let category_id = self
            .category_id
            .as_ref()
            .map(|value| normalize_optional_text(value.as_deref()));
        let variants = match &self.variants {
            None => None,
            Some(items) => {
                let mut parsed = Vec::with_capacity(items.len());
                for item in items {
                    parsed.push(item.try_into_domain()?);
                }
                Some(parsed)
            }
        };
        Ok(UpdateProduct {
            category_id,
            slug,
            name,
            description,
            enabled: self.enabled,
            variants,
        })
    }
}

fn page_request(query: &ListAdminProductsQuery) -> PageRequest {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = query.offset.unwrap_or(0);
    PageRequest { limit, offset }
}

fn parse_json_body<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T, ApiError> {
    serde_json::from_slice(body).map_err(|error| ApiError::Unprocessable(error.to_string()))
}

fn catalog_persist_error_response(error: &PersistenceError) -> Response {
    if let PersistenceError::Conflict { constraint } = error {
        let message = match *constraint {
            "product_slug" => "a product with this slug already exists",
            "product_variant_sku" => "a variant with this SKU already exists",
            "category_slug" => "a category with this slug already exists at this level",
            _ => "conflict",
        };
        return json_response(
            409,
            &ErrorBody {
                error: message.to_owned(),
                code: "conflict",
            },
        );
    }
    api_error_json_response(&ApiError::from_persist(error))
}

fn invalidate_cache(cache: Option<&CatalogCache>) {
    if let Some(cache) = cache {
        let _ = cache.invalidate_catalog();
    }
}

async fn broadcast_affected_carts(
    catalog: &CatalogRepository,
    cart_hub: Option<&CartHub>,
    affected_open_carts: &[String],
) {
    let Some(hub) = cart_hub else {
        return;
    };
    for cart_id in affected_open_carts {
        if let Ok(Some(cart)) = catalog.find_cart_by_id(cart_id).await
            && let Ok(dto) = CartResponse::try_from_cart(cart)
        {
            hub.publish(&CartRealtimeEvent::updated(dto));
        }
    }
}

/// Lists all categories as a Serenade JSON [`Response`].
pub async fn list_admin_categories_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    query: &ListAdminProductsQuery,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    match catalog.list_all_categories(page_request(query)).await {
        Ok(categories) => json_response(
            200,
            &CategoryListResponse {
                items: categories.into_iter().map(CategoryResponse::from).collect(),
            },
        ),
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Creates a category and invalidates the catalog cache.
pub async fn create_admin_category_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<CreateAdminCategoryRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let input = match request.try_into_domain() {
        Ok(input) => input,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.create_category(&input).await {
        Ok(category) => {
            invalidate_cache(cache);
            json_response(201, &CategoryResponse::from(category))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Updates a category (rename, slug, or reparent) and invalidates the catalog cache.
pub async fn patch_admin_category_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    category_id: &str,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(category_id) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<PatchAdminCategoryRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let patch = match request.try_into_domain() {
        Ok(patch) => patch,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.update_category(category_id, &patch).await {
        Ok(category) => {
            invalidate_cache(cache);
            json_response(200, &CategoryResponse::from(category))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Deletes a category (promoting children and uncategorizing products).
pub async fn delete_admin_category_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    category_id: &str,
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(category_id) {
        return api_error_json_response(&error);
    }
    match catalog.delete_category(category_id).await {
        Ok(()) => {
            invalidate_cache(cache);
            Response::new(204)
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Lists all products (including disabled) as a Serenade JSON [`Response`].
pub async fn list_admin_products_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    query: &ListAdminProductsQuery,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    match catalog.list_all_products(page_request(query)).await {
        Ok(products) => json_response(
            200,
            &{
                let mut items: Vec<ProductResponse> =
                    products.into_iter().map(ProductResponse::from).collect();
                if let Err(error) = crate::products::attach_list_images(catalog, &mut items).await {
                    return catalog_persist_error_response(&error);
                }
                ProductListResponse { items }
            },
        ),
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Fetches a single product (including disabled) with all variants.
pub async fn get_admin_product_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    let id = product_id.to_owned();
    let product = match ProductRepository::find_by_id(catalog, &id).await {
        Ok(Some(product)) => product,
        Ok(None) => return api_error_json_response(&ApiError::NotFound),
        Err(error) => return catalog_persist_error_response(&error),
    };
    match catalog.list_variants_for_product(&product.id).await {
        Ok(variants) => {
            let mut detail = ProductDetailResponse::from_parts(product, variants);
            match catalog.list_product_media(product_id).await {
                Ok(images) => {
                    detail.images = images
                        .into_iter()
                        .map(crate::media::ProductMediaResponse::from)
                        .collect();
                }
                Err(error) => return catalog_persist_error_response(&error),
            }
            json_response(200, &detail)
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Creates a product with at least one variant and invalidates the catalog cache.
pub async fn create_admin_product_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<CreateAdminProductRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let input = match request.try_into_domain() {
        Ok(input) => input,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.create_product(&input).await {
        Ok((product, variants)) => {
            invalidate_cache(cache);
            json_response(201, &ProductDetailResponse::from_parts(product, variants))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Updates product fields and optional variants, returning the full detail payload.
pub async fn patch_admin_product_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<PatchAdminProductRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let patch = match request.try_into_domain() {
        Ok(patch) => patch,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.update_product(product_id, &patch).await {
        Ok((product, variants)) => {
            invalidate_cache(cache);
            json_response(200, &ProductDetailResponse::from_parts(product, variants))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Deletes a product, clears matching cart lines, and preserves order snapshots.
pub async fn delete_admin_product_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
    cache: Option<&CatalogCache>,
    cart_hub: Option<&CartHub>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    match catalog.delete_product(product_id).await {
        Ok(affected_open_carts) => {
            invalidate_cache(cache);
            broadcast_affected_carts(catalog, cart_hub, &affected_open_carts).await;
            Response::new(204)
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Creates a variant attached to an existing product.
pub async fn create_admin_variant_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<CreateAdminVariantRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let input = match request.try_into_domain() {
        Ok(input) => input,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.create_variant(product_id, &input).await {
        Ok(variant) => {
            invalidate_cache(cache);
            json_response(201, &ProductVariantResponse::from(variant))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Updates an existing variant belonging to `product_id`.
pub async fn patch_admin_variant_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
    variant_id: &str,
    body: &[u8],
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(variant_id) {
        return api_error_json_response(&error);
    }
    let request = match parse_json_body::<UpdateAdminVariantRequest>(body) {
        Ok(request) => request,
        Err(error) => return api_error_json_response(&error),
    };
    let patch = match request.try_into_domain() {
        Ok(patch) => patch,
        Err(error) => return api_error_json_response(&error),
    };
    match catalog.update_variant(product_id, variant_id, &patch).await {
        Ok(variant) => {
            invalidate_cache(cache);
            json_response(200, &ProductVariantResponse::from(variant))
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// Deletes a variant belonging to `product_id`, clears matching cart lines, and preserves order snapshots.
pub async fn delete_admin_variant_response(
    auth: &AdminAuthConfig,
    bearer: Option<&str>,
    catalog: &CatalogRepository,
    product_id: &str,
    variant_id: &str,
    cache: Option<&CatalogCache>,
    cart_hub: Option<&CartHub>,
) -> Response {
    if let Err(error) = auth.authorize_bearer(bearer) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(product_id) {
        return api_error_json_response(&error);
    }
    if let Err(error) = ensure_request_param(variant_id) {
        return api_error_json_response(&error);
    }
    match catalog.delete_variant(product_id, variant_id).await {
        Ok(affected_open_carts) => {
            invalidate_cache(cache);
            broadcast_affected_carts(catalog, cart_hub, &affected_open_carts).await;
            Response::new(204)
        }
        Err(error) => catalog_persist_error_response(&error),
    }
}

/// `GET /v1/{admin_api_prefix}/categories` `OpenAPI` path.
#[utoipa::path(
    get,
    path = "/v1/{admin_api_prefix}/categories",
    tag = "admin-products",
    params(ListAdminProductsQuery),
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Category page", body = CategoryListResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn list_admin_categories() {}

/// `POST /v1/{admin_api_prefix}/categories` `OpenAPI` path (Serenade front).
#[utoipa::path(
    post,
    path = "/v1/{admin_api_prefix}/categories",
    tag = "admin-products",
    request_body = CreateAdminCategoryRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 201, description = "Category created", body = CategoryResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 409, description = "Duplicate slug at same level", body = ErrorBody),
        (status = 422, description = "Invalid input", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn create_admin_category() {}

/// `PUT /v1/{admin_api_prefix}/categories/{id}` `OpenAPI` path (Serenade front).
#[utoipa::path(
    put,
    path = "/v1/{admin_api_prefix}/categories/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Category UUID")),
    request_body = PatchAdminCategoryRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Category updated", body = CategoryResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Category not found", body = ErrorBody),
        (status = 409, description = "Duplicate slug at same level", body = ErrorBody),
        (status = 422, description = "Invalid input or cycle", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn put_admin_category() {}

/// `PATCH /v1/{admin_api_prefix}/categories/{id}` `OpenAPI` path (Serenade front).
#[utoipa::path(
    patch,
    path = "/v1/{admin_api_prefix}/categories/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Category UUID")),
    request_body = PatchAdminCategoryRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Category updated", body = CategoryResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Category not found", body = ErrorBody),
        (status = 409, description = "Duplicate slug at same level", body = ErrorBody),
        (status = 422, description = "Invalid input or cycle", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn patch_admin_category() {}

/// `DELETE /v1/{admin_api_prefix}/categories/{id}` `OpenAPI` path (Serenade front).
#[utoipa::path(
    delete,
    path = "/v1/{admin_api_prefix}/categories/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Category UUID")),
    security(("admin_bearer" = [])),
    responses(
        (status = 204, description = "Category deleted"),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Category not found", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn delete_admin_category() {}

/// `GET /v1/{admin_api_prefix}/products` `OpenAPI` path (Serenade front).
#[utoipa::path(
    get,
    path = "/v1/{admin_api_prefix}/products",
    tag = "admin-products",
    params(ListAdminProductsQuery),
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Product page", body = ProductListResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn list_admin_products() {}

/// `GET /v1/{admin_api_prefix}/products/{id}` `OpenAPI` path.
#[utoipa::path(
    get,
    path = "/v1/{admin_api_prefix}/products/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Product id")),
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Product with variants", body = ProductDetailResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown id", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn get_admin_product() {}

/// `POST /v1/{admin_api_prefix}/products` `OpenAPI` path.
#[utoipa::path(
    post,
    path = "/v1/{admin_api_prefix}/products",
    tag = "admin-products",
    request_body = CreateAdminProductRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 201, description = "Created product with variants", body = ProductDetailResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 409, description = "Duplicate slug or SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn create_admin_product() {}

/// `PUT /v1/{admin_api_prefix}/products/{id}` `OpenAPI` path.
#[utoipa::path(
    put,
    path = "/v1/{admin_api_prefix}/products/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Product id")),
    request_body = PatchAdminProductRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Updated product with variants", body = ProductDetailResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product or variant id", body = ErrorBody),
        (status = 409, description = "Duplicate slug or SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn put_admin_product() {}

/// `PATCH /v1/{admin_api_prefix}/products/{id}` `OpenAPI` path (Serenade front).
#[utoipa::path(
    patch,
    path = "/v1/{admin_api_prefix}/products/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Product id")),
    request_body = PatchAdminProductRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Updated product with variants", body = ProductDetailResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product or variant id", body = ErrorBody),
        (status = 409, description = "Duplicate slug or SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn patch_admin_product() {}

/// `DELETE /v1/{admin_api_prefix}/products/{id}` `OpenAPI` path.
#[utoipa::path(
    delete,
    path = "/v1/{admin_api_prefix}/products/{id}",
    tag = "admin-products",
    params(("id" = String, Path, description = "Product id")),
    security(("admin_bearer" = [])),
    responses(
        (status = 204, description = "Deleted product (matching cart lines removed; order line snapshots preserved)"),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown id", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn delete_admin_product() {}

/// `POST /v1/{admin_api_prefix}/products/{id}/variants` `OpenAPI` path.
#[utoipa::path(
    post,
    path = "/v1/{admin_api_prefix}/products/{id}/variants",
    tag = "admin-products",
    params(("id" = String, Path, description = "Product id")),
    request_body = CreateAdminVariantRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 201, description = "Created variant", body = ProductVariantResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product id", body = ErrorBody),
        (status = 409, description = "Duplicate SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn create_admin_variant() {}

/// `PUT /v1/{admin_api_prefix}/products/{id}/variants/{variant_id}` `OpenAPI` path.
#[utoipa::path(
    put,
    path = "/v1/{admin_api_prefix}/products/{id}/variants/{variant_id}",
    tag = "admin-products",
    params(
        ("id" = String, Path, description = "Product id"),
        ("variant_id" = String, Path, description = "Variant id")
    ),
    request_body = UpdateAdminVariantRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Updated variant", body = ProductVariantResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product or variant id", body = ErrorBody),
        (status = 409, description = "Duplicate SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn put_admin_variant() {}

/// `PATCH /v1/{admin_api_prefix}/products/{id}/variants/{variant_id}` `OpenAPI` path.
#[utoipa::path(
    patch,
    path = "/v1/{admin_api_prefix}/products/{id}/variants/{variant_id}",
    tag = "admin-products",
    params(
        ("id" = String, Path, description = "Product id"),
        ("variant_id" = String, Path, description = "Variant id")
    ),
    request_body = UpdateAdminVariantRequest,
    security(("admin_bearer" = [])),
    responses(
        (status = 200, description = "Updated variant", body = ProductVariantResponse),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product or variant id", body = ErrorBody),
        (status = 409, description = "Duplicate SKU", body = ErrorBody),
        (status = 422, description = "Validation error", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn patch_admin_variant() {}

/// `DELETE /v1/{admin_api_prefix}/products/{id}/variants/{variant_id}` `OpenAPI` path.
#[utoipa::path(
    delete,
    path = "/v1/{admin_api_prefix}/products/{id}/variants/{variant_id}",
    tag = "admin-products",
    params(
        ("id" = String, Path, description = "Product id"),
        ("variant_id" = String, Path, description = "Variant id")
    ),
    security(("admin_bearer" = [])),
    responses(
        (status = 204, description = "Deleted variant (matching cart lines removed; order line snapshots preserved)"),
        (status = 401, description = "Missing or invalid bearer", body = ErrorBody),
        (status = 404, description = "Unknown product or variant id", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn delete_admin_variant() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_query_string() {
        let query = ListAdminProductsQuery::from_query_string(Some("limit=5&offset=2"));
        assert_eq!(query.limit, Some(5));
        assert_eq!(query.offset, Some(2));
        assert_eq!(ListAdminProductsQuery::from_query_string(None).limit, None);
        let noisy = ListAdminProductsQuery::from_query_string(Some("&=1&foo=bar&limit=nope"));
        assert_eq!(noisy.limit, None);
        assert_eq!(noisy.offset, None);
    }

    #[test]
    fn patch_request_distinguishes_absent_and_null() {
        let absent: PatchAdminProductRequest =
            serde_json::from_str(r#"{"enabled":false}"#).unwrap();
        assert_eq!(absent.enabled, Some(false));
        assert_eq!(absent.description, None);
        assert_eq!(absent.category_id, None);

        let cleared: PatchAdminProductRequest =
            serde_json::from_str(r#"{"description":null,"category_id":null}"#).unwrap();
        assert_eq!(cleared.description, Some(None));
        assert_eq!(cleared.category_id, Some(None));

        let set: PatchAdminProductRequest =
            serde_json::from_str(r#"{"description":" New " }"#).unwrap();
        let domain = set.try_into_domain().unwrap();
        assert_eq!(domain.description, Some(Some("New".to_owned())));
    }

    #[test]
    fn openapi_stubs_are_callable() {
        list_admin_categories();
        create_admin_category();
        put_admin_category();
        patch_admin_category();
        delete_admin_category();
        list_admin_products();
        get_admin_product();
        create_admin_product();
        put_admin_product();
        patch_admin_product();
        delete_admin_product();
        create_admin_variant();
        put_admin_variant();
        patch_admin_variant();
        delete_admin_variant();
    }
}

#[cfg(all(test, feature = "persist-sqlx"))]
mod category_guard_unit_tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    #[actix_web::test]
    async fn category_handlers_reject_missing_bearer_and_nul_id() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://u:p@127.0.0.1:1/db")
            .expect("lazy pool");
        let repo = rustashop_persist_sqlx::SqlxCatalogRepository::new(pool);
        let auth = AdminAuthConfig::from_token("tok");
        assert_eq!(
            create_admin_category_response(&auth, None, &repo, b"{}", None)
                .await
                .status(),
            401
        );
        assert_eq!(
            patch_admin_category_response(&auth, None, &repo, "x", b"{}", None)
                .await
                .status(),
            401
        );
        assert_eq!(
            patch_admin_category_response(&auth, Some("tok"), &repo, "a b", b"{}", None)
                .await
                .status(),
            422
        );
        assert_eq!(
            delete_admin_category_response(&auth, None, &repo, "x", None)
                .await
                .status(),
            401
        );
        assert_eq!(
            delete_admin_category_response(&auth, Some("tok"), &repo, "a b", None)
                .await
                .status(),
            422
        );
    }
}

#[cfg(all(test, feature = "persist-sqlx"))]
mod admin_products_response_tests {
    use super::*;
    use rustashop_persist_sqlx::{SqlxCatalogRepository, migrate, seed_catalog};
    use sqlx::postgres::PgPoolOptions;

    // Shared with other rustashop-api lib tests that reset `public`.
    const SCHEMA_LOCK: i64 = 874_521;
    const HOODIE_ID: &str = "22222222-2222-2222-2222-222222222221";
    const APPAREL_ID: &str = "11111111-1111-1111-1111-111111111111";

    async fn seeded_catalog() -> (SqlxCatalogRepository, sqlx::PgPool) {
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
        (SqlxCatalogRepository::new(pool.clone()), pool)
    }

    #[allow(clippy::too_many_lines)]
    #[tokio::test]
    async fn covers_auth_and_persist_errors() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;

        assert_eq!(
            list_admin_products_response(&auth, None, &catalog, &ListAdminProductsQuery::default())
                .await
                .status(),
            401
        );
        assert_eq!(
            list_admin_categories_response(
                &auth,
                None,
                &catalog,
                &ListAdminProductsQuery::default()
            )
            .await
            .status(),
            401
        );
        let cats = list_admin_categories_response(
            &auth,
            Some("secret"),
            &catalog,
            &ListAdminProductsQuery::default(),
        )
        .await;
        assert_eq!(cats.status(), 200);
        assert_eq!(
            list_admin_products_response(
                &auth,
                Some("secret"),
                &catalog,
                &ListAdminProductsQuery::default(),
            )
            .await
            .status(),
            200
        );

        let cache = CatalogCache::with_ttl(None);
        let list_key = CatalogCache::list_key(20, 0);
        cache.put_list(&list_key, ProductListResponse { items: Vec::new() });
        assert!(cache.get_list(&list_key).is_some());

        assert_eq!(
            patch_admin_product_response(
                &auth,
                None,
                &catalog,
                HOODIE_ID,
                br#"{"enabled":false}"#,
                Some(&cache),
            )
            .await
            .status(),
            401
        );
        assert_eq!(
            patch_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                HOODIE_ID,
                br#"{"enabled":false}"#,
                Some(&cache),
            )
            .await
            .status(),
            200
        );
        assert!(cache.get_list(&list_key).is_none());

        // Restore so other suites see the seed product enabled.
        let _ = patch_admin_product_response(
            &auth,
            Some("secret"),
            &catalog,
            HOODIE_ID,
            br#"{"enabled":true}"#,
            None,
        )
        .await;

        assert_eq!(
            patch_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                "a\0b",
                br#"{"enabled":true}"#,
                None,
            )
            .await
            .status(),
            422
        );
        assert_eq!(
            patch_admin_product_response(&auth, Some("secret"), &catalog, HOODIE_ID, b"{", None)
                .await
                .status(),
            422
        );
        assert_eq!(
            patch_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                "00000000-0000-0000-0000-000000000000",
                br#"{"enabled":true}"#,
                None,
            )
            .await
            .status(),
            404
        );
        pool.close().await;
    }

    #[allow(clippy::too_many_lines)]
    #[tokio::test]
    async fn full_product_and_variant_crud_roundtrip() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let cache = CatalogCache::with_ttl(None);

        // Unauthorized create rejected.
        assert_eq!(
            create_admin_product_response(&auth, None, &catalog, b"{}", None)
                .await
                .status(),
            401
        );

        // Create rejects missing variants.
        assert_eq!(
            create_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                br#"{"name":"No Variants","variants":[]}"#,
                None,
            )
            .await
            .status(),
            422
        );

        // Create valid product with one variant.
        let create_body = format!(
            r#"{{
                "name": "Plush Owl",
                "description": "Soft plush",
                "category_id": "{APPAREL_ID}",
                "enabled": false,
                "variants": [
                    {{"sku": "OWL-S", "name": "Small", "price_minor": 1990, "currency": "eur", "stock_quantity": 12}}
                ]
            }}"#
        );
        let created = create_admin_product_response(
            &auth,
            Some("secret"),
            &catalog,
            create_body.as_bytes(),
            Some(&cache),
        )
        .await;
        assert_eq!(created.status(), 201);
        let created_dto: ProductDetailResponse = serde_json::from_slice(created.body()).unwrap();
        assert_eq!(created_dto.slug, "plush-owl");
        assert!(!created_dto.enabled);
        assert_eq!(created_dto.variants.len(), 1);
        assert_eq!(created_dto.variants[0].price.currency, "EUR");
        let product_id = created_dto.id.clone();
        let variant_id = created_dto.variants[0].id.clone();

        // Duplicate slug returns 409.
        let dup_slug = create_admin_product_response(
            &auth,
            Some("secret"),
            &catalog,
            create_body.as_bytes(),
            None,
        )
        .await;
        assert_eq!(dup_slug.status(), 409);

        // Admin GET sees disabled product with variants.
        let detail = get_admin_product_response(&auth, Some("secret"), &catalog, &product_id).await;
        assert_eq!(detail.status(), 200);
        let detail_dto: ProductDetailResponse = serde_json::from_slice(detail.body()).unwrap();
        assert_eq!(detail_dto.id, product_id);
        assert_eq!(detail_dto.variants.len(), 1);

        // Add a second variant.
        let added_var = create_admin_variant_response(
            &auth,
            Some("secret"),
            &catalog,
            &product_id,
            br#"{"sku":"OWL-L","name":"Large","price_minor":2990,"currency":"EUR","stock_quantity":5}"#,
            Some(&cache),
        )
        .await;
        assert_eq!(added_var.status(), 201);
        let added_var_dto: ProductVariantResponse =
            serde_json::from_slice(added_var.body()).unwrap();

        // Duplicate SKU returns 409.
        assert_eq!(
            create_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &product_id,
                br#"{"sku":"OWL-L","price_minor":100,"currency":"EUR","stock_quantity":1}"#,
                None,
            )
            .await
            .status(),
            409
        );

        // Patch variant price & stock.
        let patched_var = patch_admin_variant_response(
            &auth,
            Some("secret"),
            &catalog,
            &product_id,
            &added_var_dto.id,
            br#"{"price_minor":3190,"stock_quantity":3}"#,
            Some(&cache),
        )
        .await;
        assert_eq!(patched_var.status(), 200);
        let patched_var_dto: ProductVariantResponse =
            serde_json::from_slice(patched_var.body()).unwrap();
        assert_eq!(patched_var_dto.price.amount_minor, 3190);
        assert_eq!(patched_var_dto.stock_quantity, 3);

        // Patch product metadata and clear category_id.
        let patch_body = format!(
            r#"{{
                "name": "Plush Owl Deluxe",
                "category_id": null,
                "enabled": true,
                "variants": [
                    {{"id": "{variant_id}", "stock_quantity": 20}},
                    {{"sku": "OWL-XL", "name": "XL", "price_minor": 3990, "currency": "EUR", "stock_quantity": 2}}
                ]
            }}"#
        );
        let patched = patch_admin_product_response(
            &auth,
            Some("secret"),
            &catalog,
            &product_id,
            patch_body.as_bytes(),
            Some(&cache),
        )
        .await;
        assert_eq!(patched.status(), 200);
        let patched_dto: ProductDetailResponse = serde_json::from_slice(patched.body()).unwrap();
        assert_eq!(patched_dto.name, "Plush Owl Deluxe");
        assert_eq!(patched_dto.category_id, None);
        assert!(patched_dto.enabled);
        assert_eq!(patched_dto.variants.len(), 3);

        // Delete one variant.
        assert_eq!(
            delete_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &product_id,
                &added_var_dto.id,
                Some(&cache),
                None,
            )
            .await
            .status(),
            204
        );

        // Delete product returns 204 and then GET returns 404.
        assert_eq!(
            delete_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                &product_id,
                Some(&cache),
                None,
            )
            .await
            .status(),
            204
        );
        assert_eq!(
            get_admin_product_response(&auth, Some("secret"), &catalog, &product_id)
                .await
                .status(),
            404
        );
        pool.close().await;
    }

    #[tokio::test]
    async fn delete_product_and_variant_clear_open_carts_and_broadcast() {
        use rustashop_domain::{CartLine, Currency};

        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let cache = CatalogCache::with_ttl(None);
        let hub = CartHub::new();

        let created = create_admin_product_response(
            &auth,
            Some("secret"),
            &catalog,
            br#"{"name":"Removable","variants":[{"sku":"REM-1","price_minor":500,"currency":"EUR","stock_quantity":3},{"sku":"REM-2","price_minor":700,"currency":"EUR","stock_quantity":2}]}"#,
            Some(&cache),
        )
        .await;
        assert_eq!(created.status(), 201);
        let dto: ProductDetailResponse = serde_json::from_slice(created.body()).unwrap();

        let mut cart = catalog
            .create_cart(&Currency::new("EUR").unwrap())
            .await
            .expect("cart");
        let v1 = rustashop_domain::ProductVariant {
            id: dto.variants[0].id.clone(),
            product_id: dto.id.clone(),
            sku: dto.variants[0].sku.clone(),
            name: dto.variants[0].name.clone(),
            price: rustashop_domain::Money::new(500, Currency::new("EUR").unwrap()),
            stock_quantity: 3,
        };
        let v2 = rustashop_domain::ProductVariant {
            id: dto.variants[1].id.clone(),
            product_id: dto.id.clone(),
            sku: dto.variants[1].sku.clone(),
            name: dto.variants[1].name.clone(),
            price: rustashop_domain::Money::new(700, Currency::new("EUR").unwrap()),
            stock_quantity: 2,
        };
        cart.upsert_line(
            CartLine::from_variant(
                "44444444-4444-4444-4444-444444444451".to_owned(),
                cart.id.clone(),
                &v1,
                dto.name.clone(),
                1,
            )
            .unwrap(),
        )
        .unwrap();
        cart.upsert_line(
            CartLine::from_variant(
                "44444444-4444-4444-4444-444444444452".to_owned(),
                cart.id.clone(),
                &v2,
                dto.name.clone(),
                1,
            )
            .unwrap(),
        )
        .unwrap();
        catalog.save_cart(&cart).await.expect("save cart");

        let mut rx = hub.subscribe(&cart.id);

        // Delete variant 1 while in open cart -> 204 and WS update has only variant 2.
        assert_eq!(
            delete_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &dto.id,
                &v1.id,
                Some(&cache),
                Some(&hub),
            )
            .await
            .status(),
            204
        );
        let msg1 = rx.recv().await.expect("cart.updated after variant delete");
        assert!(msg1.contains("REM-2"));
        assert!(!msg1.contains("REM-1"));

        // Delete product while variant 2 is in open cart -> 204 and WS update has empty lines.
        assert_eq!(
            delete_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                &dto.id,
                Some(&cache),
                Some(&hub),
            )
            .await
            .status(),
            204
        );
        let msg2 = rx.recv().await.expect("cart.updated after product delete");
        assert!(msg2.contains("\"lines\":[]"));
        let refreshed = catalog
            .find_cart_by_id(&cart.id)
            .await
            .expect("reload cart")
            .expect("cart still exists");
        assert_eq!(refreshed.lines.len(), 0);

        pool.close().await;
    }

    #[tokio::test]
    async fn covers_auth_and_invalid_json_errors() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let query = ListAdminProductsQuery::default();
        let cache = CatalogCache::with_ttl(None);
        let generic = catalog_persist_error_response(&PersistenceError::Conflict {
            constraint: "other_constraint",
        });
        assert_eq!(generic.status(), 409);
        assert!(String::from_utf8_lossy(generic.body()).contains("conflict"));
        assert_eq!(
            list_admin_categories_response(&auth, None, &catalog, &query)
                .await
                .status(),
            401
        );
        assert_eq!(
            get_admin_product_response(&auth, None, &catalog, "x")
                .await
                .status(),
            401
        );
        assert_eq!(
            delete_admin_product_response(&auth, None, &catalog, "x", None, None)
                .await
                .status(),
            401
        );
        assert_eq!(
            create_admin_variant_response(&auth, None, &catalog, "x", b"{}", None)
                .await
                .status(),
            401
        );
        assert_eq!(
            patch_admin_variant_response(&auth, None, &catalog, "x", "y", b"{}", None)
                .await
                .status(),
            401
        );
        assert_eq!(
            delete_admin_variant_response(&auth, None, &catalog, "x", "y", None, None)
                .await
                .status(),
            401
        );
        assert_eq!(
            create_admin_product_response(&auth, Some("secret"), &catalog, b"{", Some(&cache))
                .await
                .status(),
            422
        );
        assert_eq!(
            patch_admin_product_response(&auth, Some("secret"), &catalog, "p", b"{", Some(&cache))
                .await
                .status(),
            422
        );
        assert_eq!(
            create_admin_variant_response(&auth, Some("secret"), &catalog, "p", b"{", Some(&cache))
                .await
                .status(),
            422
        );
        assert_eq!(
            patch_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                "p",
                "v",
                b"{",
                Some(&cache)
            )
            .await
            .status(),
            422
        );
        pool.close().await;
    }

    #[tokio::test]
    async fn covers_nul_param_errors() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        assert_eq!(
            get_admin_product_response(&auth, Some("secret"), &catalog, "a\0b")
                .await
                .status(),
            422
        );
        assert_eq!(
            delete_admin_product_response(&auth, Some("secret"), &catalog, "a\0b", None, None)
                .await
                .status(),
            422
        );
        assert_eq!(
            create_admin_variant_response(&auth, Some("secret"), &catalog, "a\0b", b"{}", None)
                .await
                .status(),
            422
        );
        assert_eq!(
            patch_admin_variant_response(&auth, Some("secret"), &catalog, "a\0b", "v", b"{}", None)
                .await
                .status(),
            422
        );
        assert_eq!(
            patch_admin_variant_response(&auth, Some("secret"), &catalog, "p", "a\0b", b"{}", None)
                .await
                .status(),
            422
        );
        assert_eq!(
            delete_admin_variant_response(&auth, Some("secret"), &catalog, "a\0b", "v", None, None)
                .await
                .status(),
            422
        );
        assert_eq!(
            delete_admin_variant_response(&auth, Some("secret"), &catalog, "p", "a\0b", None, None)
                .await
                .status(),
            422
        );
        pool.close().await;
    }

    #[tokio::test]
    async fn covers_payload_validation_errors() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let cache = CatalogCache::with_ttl(None);
        let bad_create_var = br#"{"name":"Bad","variants":[{"sku":" ","price_minor":100,"currency":"EUR","stock_quantity":1}]}"#;
        assert_eq!(
            create_admin_product_response(
                &auth,
                Some("secret"),
                &catalog,
                bad_create_var,
                Some(&cache)
            )
            .await
            .status(),
            422
        );
        for bad_patch in [
            br#"{"slug":"   "}"#.as_slice(),
            br#"{"variants":[{"sku":"X","price_minor":100,"currency":"EUR","stock_quantity":-1}]}"#
                .as_slice(),
            br#"{"variants":[{"price_minor":100,"currency":"EUR"}]}"#.as_slice(),
            br#"{"variants":[{"sku":"X","currency":"EUR"}]}"#.as_slice(),
            br#"{"variants":[{"sku":"X","price_minor":100}]}"#.as_slice(),
        ] {
            assert_eq!(
                patch_admin_product_response(
                    &auth,
                    Some("secret"),
                    &catalog,
                    "11111111-1111-1111-1111-111111111111",
                    bad_patch,
                    Some(&cache)
                )
                .await
                .status(),
                422
            );
        }
        assert_eq!(
            create_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                "11111111-1111-1111-1111-111111111111",
                br#"{"sku":" ","price_minor":100,"currency":"EUR","stock_quantity":0}"#,
                Some(&cache)
            )
            .await
            .status(),
            422
        );
        for bad_var_patch in [
            br#"{"sku":" "}"#.as_slice(),
            br#"{"currency":"XX"}"#.as_slice(),
            br#"{"price_minor":-5}"#.as_slice(),
            br#"{"stock_quantity":-1}"#.as_slice(),
        ] {
            assert_eq!(
                patch_admin_variant_response(
                    &auth,
                    Some("secret"),
                    &catalog,
                    "11111111-1111-1111-1111-111111111111",
                    "22222222-2222-2222-2222-222222222222",
                    bad_var_patch,
                    Some(&cache)
                )
                .await
                .status(),
                422
            );
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn covers_closed_pool_and_missing_cart_broadcast() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let query = ListAdminProductsQuery::default();
        let cache = CatalogCache::with_ttl(None);
        let created = create_admin_product_response(&auth, Some("secret"), &catalog, br#"{"name":"Notebook","variants":[{"sku":"NBK-1","name":"Red","price_minor":900,"currency":"EUR","stock_quantity":2}]}"#, Some(&cache)).await;
        assert_eq!(created.status(), 201);
        let prod: ProductDetailResponse = serde_json::from_slice(created.body()).unwrap();
        let patched_var = patch_admin_variant_response(
            &auth,
            Some("secret"),
            &catalog,
            &prod.id,
            &prod.variants[0].id,
            br#"{"sku":"NBK-1B","name":null,"currency":"EUR","price_minor":950}"#,
            Some(&cache),
        )
        .await;
        assert_eq!(patched_var.status(), 200);
        broadcast_affected_carts(
            &catalog,
            Some(&CartHub::new()),
            &["99999999-9999-9999-9999-999999999999".to_owned()],
        )
        .await;
        let seeded_id = prod.id.clone();
        let variant_key = prod.variants[0].id.clone();
        pool.close().await;
        assert_eq!(
            list_admin_categories_response(&auth, Some("secret"), &catalog, &query)
                .await
                .status(),
            500
        );
        assert_eq!(
            list_admin_products_response(&auth, Some("secret"), &catalog, &query)
                .await
                .status(),
            500
        );
        assert_eq!(
            get_admin_product_response(&auth, Some("secret"), &catalog, &seeded_id)
                .await
                .status(),
            500
        );
        assert_eq!(
            delete_admin_product_response(&auth, Some("secret"), &catalog, &seeded_id, None, None)
                .await
                .status(),
            500
        );
        assert_eq!(
            create_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &seeded_id,
                br#"{"sku":"NBK-X","price_minor":100,"currency":"EUR","stock_quantity":1}"#,
                None
            )
            .await
            .status(),
            500
        );
        assert_eq!(
            patch_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &seeded_id,
                &variant_key,
                br#"{"stock_quantity":3}"#,
                None
            )
            .await
            .status(),
            500
        );
        assert_eq!(
            delete_admin_variant_response(
                &auth,
                Some("secret"),
                &catalog,
                &seeded_id,
                &variant_key,
                None,
                None
            )
            .await
            .status(),
            500
        );
    }

    #[tokio::test]
    async fn get_admin_product_maps_list_variants_error() {
        let auth = AdminAuthConfig::from_token("secret");
        let (catalog, pool) = seeded_catalog().await;
        let list = list_admin_products_response(
            &auth,
            Some("secret"),
            &catalog,
            &ListAdminProductsQuery::default(),
        )
        .await;
        let page: ProductListResponse = serde_json::from_slice(list.body()).unwrap();
        let pid = page.items[0].id.clone();
        sqlx::query("DROP TABLE product_variant CASCADE")
            .execute(&pool)
            .await
            .expect("drop product_variant");
        assert_eq!(
            get_admin_product_response(&auth, Some("secret"), &catalog, &pid)
                .await
                .status(),
            500
        );
        sqlx::query("DROP SCHEMA public CASCADE")
            .execute(&pool)
            .await
            .expect("drop");
        sqlx::query("CREATE SCHEMA public")
            .execute(&pool)
            .await
            .expect("create");
        rustashop_persist_sqlx::migrate(&pool)
            .await
            .expect("migrate");
        rustashop_persist_sqlx::seed_catalog(&pool)
            .await
            .expect("seed");
        pool.close().await;
    }
}
