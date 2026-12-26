//! Public category tree and category-filtered product handlers (JSON via Serenade front).

use rustashop_domain::{CategoryTreeNode, build_category_tree};
use rustashop_persist::CatalogRepository;
use serde::{Deserialize, Serialize};
#[allow(unused_imports)]
use serde_json::json;
use serenade_http::Response;
use utoipa::ToSchema;

use crate::catalog_cache::CatalogCache;
use crate::error::{ApiError, ErrorBody, api_error_json_response, json_response};
use crate::products::{ListProductsQuery, ProductListResponse, ProductResponse, page_request};
use crate::request_param::ensure_request_param;

/// Nested category node returned by `GET /v1/categories`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[schema(example = json!({
    "id": "11111111-1111-1111-1111-111111111111",
    "parent_id": null,
    "slug": "apparel",
    "name": "Apparel",
    "children": []
}))]
pub struct CategoryTreeNodeResponse {
    /// Stable identifier.
    pub id: String,
    /// Optional parent category id.
    pub parent_id: Option<String>,
    /// URL slug unique within the parent.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Child categories ordered by slug.
    #[schema(no_recursion)]
    pub children: Vec<Self>,
}

impl From<CategoryTreeNode> for CategoryTreeNodeResponse {
    fn from(node: CategoryTreeNode) -> Self {
        Self {
            id: node.id,
            parent_id: node.parent_id,
            slug: node.slug,
            name: node.name,
            children: node.children.into_iter().map(Self::from).collect(),
        }
    }
}

/// Tree payload for `GET /v1/categories`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub struct CategoryTreeResponse {
    /// Root category nodes (each with nested `children`).
    pub items: Vec<CategoryTreeNodeResponse>,
}

/// Returns the full public category tree as a Serenade JSON [`Response`].
pub async fn list_categories_response(
    catalog: &CatalogRepository,
    cache: Option<&CatalogCache>,
) -> Response {
    let cache_key = CatalogCache::category_tree_key();
    if let Some(cache) = cache
        && let Some(hit) = cache.get_category_tree(&cache_key)
    {
        return json_response(200, hit.as_ref());
    }
    match catalog.list_category_tree_rows().await {
        Ok(rows) => {
            let body = CategoryTreeResponse {
                items: build_category_tree(&rows)
                    .into_iter()
                    .map(CategoryTreeNodeResponse::from)
                    .collect(),
            };
            if let Some(cache) = cache {
                cache.put_category_tree(&cache_key, body.clone());
            }
            json_response(200, &body)
        }
        Err(error) => api_error_json_response(&ApiError::from_persist(&error)),
    }
}

/// Lists enabled products in the category matching `slug` (including descendants).
pub async fn list_category_products_response(
    catalog: &CatalogRepository,
    slug: &str,
    query: &ListProductsQuery,
    cache: Option<&CatalogCache>,
) -> Response {
    if let Err(error) = ensure_request_param(slug) {
        return api_error_json_response(&error);
    }
    let page = page_request(query);
    let cache_key = CatalogCache::category_products_key(slug, page.limit, page.offset);
    if let Some(cache) = cache
        && let Some(hit) = cache.get_list(&cache_key)
    {
        return json_response(200, hit.as_ref());
    }
    match catalog
        .list_enabled_products_by_category_slug(slug, page)
        .await
    {
        Ok(Some(items)) => {
            let body = ProductListResponse {
                items: items.into_iter().map(ProductResponse::from).collect(),
            };
            if let Some(cache) = cache {
                cache.put_list(&cache_key, body.clone());
            }
            json_response(200, &body)
        }
        Ok(None) => api_error_json_response(&ApiError::NotFound),
        Err(error) => api_error_json_response(&ApiError::from_persist(&error)),
    }
}

/// `GET /v1/categories` `OpenAPI` path (served by the Serenade HTTP front controller).
#[utoipa::path(
    get,
    path = "/v1/categories",
    tag = "categories",
    responses((status = 200, description = "Category tree", body = CategoryTreeResponse))
)]
#[allow(clippy::missing_const_for_fn)]
pub fn list_categories() {}

/// `GET /v1/categories/{slug}/products` `OpenAPI` path (served by the Serenade HTTP front controller).
#[utoipa::path(
    get,
    path = "/v1/categories/{slug}/products",
    tag = "categories",
    params(
        ("slug" = String, Path, description = "Category URL slug"),
        ListProductsQuery
    ),
    responses(
        (status = 200, description = "Enabled products in category subtree", body = ProductListResponse),
        (status = 404, description = "Category not found", body = ErrorBody)
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn list_category_products() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_stubs_are_callable() {
        list_categories();
        list_category_products();
    }

    #[test]
    fn converts_nested_domain_tree() {
        let node = CategoryTreeNode {
            id: "root".to_owned(),
            parent_id: None,
            slug: "apparel".to_owned(),
            name: "Apparel".to_owned(),
            children: vec![CategoryTreeNode {
                id: "child".to_owned(),
                parent_id: Some("root".to_owned()),
                slug: "hoodies".to_owned(),
                name: "Hoodies".to_owned(),
                children: Vec::new(),
            }],
        };
        let converted = CategoryTreeNodeResponse::from(node);
        assert_eq!(converted.slug, "apparel");
        assert_eq!(converted.children.len(), 1);
        assert_eq!(converted.children[0].slug, "hoodies");
    }

    #[cfg(feature = "persist-sqlx")]
    #[actix_web::test]
    async fn category_responses_cover_nul_slug_and_db_errors() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://u:p@127.0.0.1:1/db")
            .expect("lazy pool");
        let repo = rustashop_persist_sqlx::SqlxCatalogRepository::new(pool);
        assert_eq!(list_categories_response(&repo, None).await.status(), 500);
        assert_eq!(
            list_category_products_response(&repo, "a\0b", &ListProductsQuery::default(), None)
                .await
                .status(),
            422
        );
        assert_eq!(
            list_category_products_response(&repo, "apparel", &ListProductsQuery::default(), None)
                .await
                .status(),
            500
        );
    }
}
