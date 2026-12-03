use std::collections::HashMap;

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, Product};
use crate::head::HeadCtx;
use crate::token::{TokenCtx, use_token};

include!(concat!(env!("OUT_DIR"), "/rangular/products_page_view.rs"));

/// Products list via shared `products_page` Host template.
#[component]
pub fn ProductsPage() -> impl IntoView {
    let tokens = use_token();
    let head = HeadCtx::expect();
    let products = RwSignal::new(Vec::<Product>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        head.set_products();
    });

    Effect::new(move |_| {
        let _ = tokens.token.get();
        spawn_reload(tokens, products, busy, error);
    });

    move || {
        products_page_view(HostCell::new(ProductsPageHost {
            products: products.get(),
            busy: busy.get(),
            error: error.get(),
            has_token: tokens.has_token(),
            tokens,
            products_sig: products,
            busy_sig: busy,
            error_sig: error,
        }))
    }
}

fn spawn_reload(
    tokens: TokenCtx,
    products: RwSignal<Vec<Product>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
) {
    let token = tokens.token.get();
    if token.is_empty() {
        products.set(Vec::new());
        error.set(None);
        return;
    }
    busy.set(true);
    error.set(None);
    leptos::task::spawn_local(async move {
        match api::list_products(&token).await {
            Ok(items) => products.set(items),
            Err(msg) => {
                error.set(Some(msg));
                products.set(Vec::new());
            }
        }
        busy.set(false);
    });
}

struct ProductsPageHost {
    products: Vec<Product>,
    busy: bool,
    error: Option<String>,
    has_token: bool,
    tokens: TokenCtx,
    products_sig: RwSignal<Vec<Product>>,
    busy_sig: RwSignal<bool>,
    error_sig: RwSignal<Option<String>>,
}

impl ProductsPageHost {
    fn products_map(&self) -> HashMap<&str, &Product> {
        self.products
            .iter()
            .map(|product| (product.id.as_str(), product))
            .collect()
    }

    fn product_str(&self, id: &str, field: fn(&Product) -> String) -> Value {
        Value::Str(
            self.products_map()
                .get(id)
                .map_or_default(|product| field(product)),
        )
    }
}

impl Host for ProductsPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        let empty = self.products.is_empty();
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.busy && empty && self.has_token)),
            "needsToken" => Some(Value::Bool(!self.has_token)),
            "empty" => Some(Value::Bool(self.has_token && !self.busy && empty)),
            "hasProducts" => Some(Value::Bool(self.has_token && !empty)),
            "busy" => Some(Value::Bool(self.busy)),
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
        match name {
            "productName" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.product_str(id, |product| product.name.clone()))
            }
            "productSlug" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.product_str(id, |product| product.slug.clone()))
            }
            "productEnabled" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.product_str(id, |product| {
                    if product.enabled {
                        "yes".to_owned()
                    } else {
                        "no".to_owned()
                    }
                }))
            }
            "reload" => {
                spawn_reload(
                    self.tokens,
                    self.products_sig,
                    self.busy_sig,
                    self.error_sig,
                );
                Ok(Value::Unit)
            }
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}
