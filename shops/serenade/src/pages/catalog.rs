use std::collections::HashMap;

use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, CategoryTreeNode, Product};
use crate::head::HeadCtx;
use crate::visual::{product_monogram, product_visual_class};

include!(concat!(env!("OUT_DIR"), "/rangular/product_list_view.rs"));

#[derive(Clone, Debug)]
struct FlatCategoryLink {
    slug: String,
    name: String,
    label: String,
}

fn flatten_categories(nodes: &[CategoryTreeNode], prefix: &[String], out: &mut Vec<FlatCategoryLink>) {
    for node in nodes {
        let mut path = prefix.to_vec();
        path.push(node.name.clone());
        out.push(FlatCategoryLink {
            slug: node.slug.clone(),
            name: node.name.clone(),
            label: path.join(" › "),
        });
        if !node.children.is_empty() {
            flatten_categories(&node.children, &path, out);
        }
    }
}

/// Catalog from `GET /v1/products` or `GET /v1/categories/{slug}/products`.
#[component]
pub fn CatalogPage() -> impl IntoView {
    let head = HeadCtx::expect();
    let params = use_params_map();
    let active_slug = move || params.read().get("slug");
    let products = RwSignal::new(Vec::<Product>::new());
    let categories = RwSignal::new(Vec::<FlatCategoryLink>::new());
    let loading = RwSignal::new(true);
    let error = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        head.set_catalog();
    });

    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(body) = api::list_categories().await {
                let mut flat = Vec::new();
                flatten_categories(&body.items, &[], &mut flat);
                categories.set(flat);
            }
        });
    });

    Effect::new(move |_| {
        let slug = active_slug();
        leptos::task::spawn_local(async move {
            loading.set(true);
            error.set(None);
            let result = match slug {
                Some(ref cat_slug) => api::list_category_products(cat_slug).await,
                None => api::list_products().await,
            };
            match result {
                Ok(body) => {
                    products.set(body.items.into_iter().filter(Product::is_listed).collect());
                }
                Err(err) => {
                    products.set(Vec::new());
                    error.set(Some(err));
                }
            }
            loading.set(false);
        });
    });

    move || {
        product_list_view(HostCell::new(ProductListHost {
            products: products.get(),
            categories: categories.get(),
            active_slug: active_slug(),
            loading: loading.get(),
            error: error.get(),
        }))
    }
}

struct ProductListHost {
    products: Vec<Product>,
    categories: Vec<FlatCategoryLink>,
    active_slug: Option<String>,
    loading: bool,
    error: Option<String>,
}

impl ProductListHost {
    fn by_id(&self) -> HashMap<&str, &Product> {
        self.products
            .iter()
            .map(|product| (product.id.as_str(), product))
            .collect()
    }

    fn product_field(&self, id: &str, field: fn(&Product) -> String) -> Value {
        Value::Str(
            self.by_id()
                .get(id)
                .map_or_default(|product| field(product)),
        )
    }

    fn active_category_label(&self) -> String {
        let Some(ref slug) = self.active_slug else {
            return "All products".to_owned();
        };
        self.categories
            .iter()
            .find(|cat| &cat.slug == slug)
            .map_or_else(|| slug.clone(), |cat| cat.name.clone())
    }
}

impl Host for ProductListHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.loading)),
            "hasActiveCategory" => Some(Value::Bool(self.active_slug.is_some())),
            "activeCategoryLabel" => Some(Value::Str(self.active_category_label())),
            "catalogHeading" => Some(Value::Str(if self.active_slug.is_some() {
                self.active_category_label()
            } else {
                "Catalog".to_owned()
            })),
            "hasCategories" => Some(Value::Bool(!self.categories.is_empty())),
            "categorySlugs" => Some(Value::List(
                self.categories
                    .iter()
                    .map(|cat| Value::Str(cat.slug.clone()))
                    .collect(),
            )),
            "allCategoriesClass" => Some(Value::Str(if self.active_slug.is_some() {
                "catalog__category-pill".to_owned()
            } else {
                "catalog__category-pill catalog__category-pill--active".to_owned()
            })),
            "empty" => Some(Value::Bool(
                !self.loading
                    && self.error.is_none()
                    && self.active_slug.is_none()
                    && self.products.is_empty(),
            )),
            "emptyCategory" => Some(Value::Bool(
                !self.loading
                    && self.error.is_none()
                    && self.active_slug.is_some()
                    && self.products.is_empty(),
            )),
            "hasProducts" => Some(Value::Bool(!self.products.is_empty())),
            "hasSearch" | "emptySearch" => Some(Value::Bool(false)),
            "searchQuery" => Some(Value::Str(String::new())),
            "sortOrder" => Some(Value::Str("featured".to_owned())),
            "productCountLabel" => Some(Value::Str(if self.products.len() == 1 {
                "1 product".to_owned()
            } else {
                format!("{} products", self.products.len())
            })),
            "productIds" => Some(Value::List(
                self.products
                    .iter()
                    .map(|product| Value::Str(product.id.clone()))
                    .collect(),
            )),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        let arg = args.first().and_then(Value::as_str).unwrap_or("");
        Ok(match name {
            "categoryHref" => Value::Str(format!("/categories/{arg}")),
            "categoryLabel" => Value::Str(
                self.categories
                    .iter()
                    .find(|cat| cat.slug == arg)
                    .map_or_else(|| arg.to_owned(), |cat| cat.label.clone()),
            ),
            "categoryLinkClass" => Value::Str(if self.active_slug.as_deref() == Some(arg) {
                "catalog__category-pill catalog__category-pill--active".to_owned()
            } else {
                "catalog__category-pill".to_owned()
            }),
            "detailHref" => Value::Str(format!("/products/{arg}")),
            "productName" => self.product_field(arg, |product| product.name.clone()),
            "productSlug" => self.product_field(arg, |product| product.slug.clone()),
            "productDescription" => self.product_field(arg, |product| {
                product.description.clone().unwrap_or_default()
            }),
            "productImageSrc" => self.product_field(arg, |product| {
                crate::api::cover_image(&product.images)
                    .map_or_else(String::new, |image| crate::api::media_url(&image.url))
            }),
            "productImageAlt" => self.product_field(arg, |product| {
                crate::api::cover_image(&product.images)
                    .and_then(|image| image.alt_text.clone())
                    .filter(|alt| !alt.is_empty())
                    .unwrap_or_else(|| product.name.clone())
            }),
            "productMonogram" => self.product_field(arg, |product| product_monogram(&product.name)),
            "productVisualClass" => self.product_field(arg, |product| {
                let seed = if product.slug.is_empty() {
                    &product.name
                } else {
                    &product.slug
                };
                product_visual_class(seed)
            }),
            "reload" | "clearSearch" | "setSort" => Value::Unit,
            _ => return Err(HostError::UnknownMember(name.to_owned())),
        })
    }
}
