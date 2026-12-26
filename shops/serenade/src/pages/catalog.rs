use std::collections::HashMap;

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, Product};
use crate::head::HeadCtx;
use crate::visual::{product_monogram, product_visual_class};

include!(concat!(env!("OUT_DIR"), "/rangular/product_list_view.rs"));

/// Catalog from `GET /v1/products` (shared `product_list` template).
#[component]
pub fn CatalogPage() -> impl IntoView {
    let head = HeadCtx::expect();
    let products = RwSignal::new(Vec::<Product>::new());
    let loading = RwSignal::new(true);
    let error = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        head.set_catalog();
    });

    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            loading.set(true);
            error.set(None);
            match api::list_products().await {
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
            loading: loading.get(),
            error: error.get(),
        }))
    }
}

struct ProductListHost {
    products: Vec<Product>,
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
}

impl Host for ProductListHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.loading)),
            "empty" => Some(Value::Bool(
                !self.loading && self.error.is_none() && self.products.is_empty(),
            )),
            "hasProducts" => Some(Value::Bool(!self.products.is_empty())),
            "hasSearch" => Some(Value::Bool(false)),
            "searchQuery" => Some(Value::Str(String::new())),
            "sortOrder" => Some(Value::Str("featured".to_owned())),
            "emptySearch" => Some(Value::Bool(false)),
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
        let id = args.first().and_then(Value::as_str).unwrap_or("");
        Ok(match name {
            "detailHref" => Value::Str(format!("/products/{id}")),
            "productName" => self.product_field(id, |product| product.name.clone()),
            "productSlug" => self.product_field(id, |product| product.slug.clone()),
            "productDescription" => self.product_field(id, |product| {
                product.description.clone().unwrap_or_default()
            }),
            "productMonogram" => self.product_field(id, |product| product_monogram(&product.name)),
            "productVisualClass" => self.product_field(id, |product| {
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
