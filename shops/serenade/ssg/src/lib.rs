//! Shared Serenade shop HTML (SSG prerender + Universal request render).

use std::collections::HashMap;
use std::sync::Once;

use anyhow::bail;
use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};
use serde::Deserialize;
use serenade_view::{
    Document, DocumentAssets, ManagedLink, ManagedMeta, ManagedTitle, RenderedDocument,
    TrunkAssetManifest, initialize_leptos_ssr,
};

include!(concat!(env!("OUT_DIR"), "/rangular/product_list_view.rs"));
include!(concat!(env!("OUT_DIR"), "/rangular/product_detail_view.rs"));
include!(concat!(env!("OUT_DIR"), "/rangular/cart_page_view.rs"));
include!(concat!(env!("OUT_DIR"), "/rangular/discover_page_view.rs"));

#[derive(Clone, Debug, Deserialize)]
pub struct Money {
    pub amount_minor: i64,
    pub currency: String,
}

impl Money {
    fn display(&self) -> String {
        let negative = self.amount_minor < 0;
        let abs = self.amount_minor.unsigned_abs();
        let major = abs / 100;
        let cents = abs % 100;
        if negative {
            format!("-{major}.{cents:02} {}", self.currency)
        } else {
            format!("{major}.{cents:02} {}", self.currency)
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Product {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProductListResponse {
    pub items: Vec<Product>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProductVariant {
    pub id: String,
    pub sku: String,
    pub name: Option<String>,
    pub price: Money,
    pub stock_quantity: i32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProductDetail {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    pub variants: Vec<ProductVariant>,
}

pub struct Site {
    pub public_url: String,
    pub assets: DocumentAssets,
}

impl Site {
    pub fn from_manifest(manifest: &TrunkAssetManifest) -> anyhow::Result<Self> {
        let [bundle] = manifest.wasm.as_slice() else {
            bail!("SSG needs exactly one Trunk WASM bundle to load the shop");
        };
        if bundle.app_type != "main" || !bundle.inject_scripts {
            bail!("SSG needs one main Trunk WASM bundle with script injection");
        }
        Ok(Self {
            public_url: format!("{}/", manifest.public_url.trim_end_matches('/')),
            assets: manifest.document_assets()?,
        })
    }

    pub fn canonical(&self, route: &str) -> String {
        match route.trim_matches('/') {
            "" => self.public_url.clone(),
            path => format!("{}{path}/", self.public_url),
        }
    }
}

pub struct RouteMeta {
    pub path: String,
    pub title: String,
    pub description: String,
}

pub fn initialize() -> anyhow::Result<()> {
    static INITIALIZE: Once = Once::new();
    let mut result = Ok(());
    INITIALIZE.call_once(|| result = initialize_leptos_ssr());
    Ok(result?)
}

fn shell(children: AnyView) -> AnyView {
    view! {
        <div class="shell">
            <header class="shell__bar">
                <div class="shell__inner">
                    <a class="shell__brand" href="/">
                        <span class="shell__name">"rustashop"</span>
                    </a>
                    <nav class="shell__nav" aria-label="Shop">
                        <a href="/">"Catalog"</a>
                        <a href="/discover/">"Discover"</a>
                        <a href="/cart/">"Cart"</a>
                    </nav>
                </div>
            </header>
            <main class="shell__main">{children}</main>
        </div>
    }
    .into_any()
}

struct ProductListHost {
    pub products: Vec<Product>,
}

impl Host for ProductListHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(false)),
            "errorMessage" => Some(Value::Str(String::new())),
            "loading" => Some(Value::Bool(false)),
            "empty" => Some(Value::Bool(self.products.is_empty())),
            "hasProducts" => Some(Value::Bool(!self.products.is_empty())),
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
        let product = self.products.iter().find(|product| product.id == id);
        Ok(match name {
            "detailHref" => Value::Str(format!("/products/{id}/")),
            "productName" => Value::Str(product.map(|p| p.name.clone()).unwrap_or_default()),
            "productSlug" => Value::Str(product.map(|p| p.slug.clone()).unwrap_or_default()),
            "productDescription" => Value::Str(
                product
                    .and_then(|p| p.description.clone())
                    .unwrap_or_default(),
            ),
            _ => return Err(HostError::UnknownMember(name.to_owned())),
        })
    }
}

struct ProductDetailHost {
    pub product: ProductDetail,
    pub selected_variant: String,
}

impl Host for ProductDetailHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(false)),
            "errorMessage" => Some(Value::Str(String::new())),
            "loading" => Some(Value::Bool(false)),
            "hasProduct" => Some(Value::Bool(true)),
            "productName" => Some(Value::Str(self.product.name.clone())),
            "productSlug" => Some(Value::Str(self.product.slug.clone())),
            "productDescription" => Some(Value::Str(
                self.product.description.clone().unwrap_or_default(),
            )),
            "notice" => Some(Value::Str(String::new())),
            "emptyVariants" => Some(Value::Bool(self.product.variants.is_empty())),
            "hasVariants" => Some(Value::Bool(!self.product.variants.is_empty())),
            "variantIds" => Some(Value::List(
                self.product
                    .variants
                    .iter()
                    .map(|variant| Value::Str(variant.id.clone()))
                    .collect(),
            )),
            "selectedVariantId" => Some(Value::Str(self.selected_variant.clone())),
            "quantity" => Some(Value::Str("1".to_owned())),
            "adding" => Some(Value::Bool(false)),
            "addDisabled" => Some(Value::Bool(self.selected_variant.is_empty())),
            "addLabel" => Some(Value::Str("Add to cart".to_owned())),
            "catalogHref" => Some(Value::Str("/".to_owned())),
            "cartHref" => Some(Value::Str("/cart/".to_owned())),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        let id = args.first().and_then(Value::as_str).unwrap_or("");
        let by_id: HashMap<&str, &ProductVariant> = self
            .product
            .variants
            .iter()
            .map(|variant| (variant.id.as_str(), variant))
            .collect();
        Ok(match name {
            "variantLabel" => Value::Str(by_id.get(id).map_or_else(String::new, |variant| {
                let title = variant.name.clone().unwrap_or_else(|| variant.sku.clone());
                format!(
                    "{title} - {} (stock {})",
                    variant.price.display(),
                    variant.stock_quantity
                )
            })),
            "setVariant" | "setQuantity" | "addToCart" => Value::Unit,
            _ => return Err(HostError::UnknownMember(name.to_owned())),
        })
    }
}

struct CartPageHost;

impl Host for CartPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(false)),
            "errorMessage" => Some(Value::Str(String::new())),
            "loading" => Some(Value::Bool(false)),
            "empty" => Some(Value::Bool(true)),
            "hasLines" => Some(Value::Bool(false)),
            "busy" => Some(Value::Bool(false)),
            "checkingOut" => Some(Value::Bool(false)),
            "checkoutDisabled" => Some(Value::Bool(true)),
            "catalogHref" => Some(Value::Str("/".to_owned())),
            "cartTotal" => Some(Value::Str(String::new())),
            "lineIds" => Some(Value::List(Vec::new())),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, _: &[Value]) -> Result<Value, HostError> {
        match name {
            "lineName" | "lineSku" | "lineQty" | "lineUnit" | "lineTotal" | "setQuantity"
            | "remove" | "placeOrder" => Ok(Value::Str(String::new())),
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}

struct DiscoverPageHost;

impl Host for DiscoverPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(false)),
            "errorMessage" => Some(Value::Str(String::new())),
            "busy" => Some(Value::Bool(false)),
            "hasHits" => Some(Value::Bool(false)),
            "hitIds" => Some(Value::List(Vec::new())),
            "emptyTools" => Some(Value::Bool(true)),
            "toolNames" => Some(Value::List(Vec::new())),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, _: &[Value]) -> Result<Value, HostError> {
        match name {
            "hitHref" | "hitName" | "toolSummary" | "toolEffect" | "toolApprove" | "toolOpenapi"
            | "runListProducts" => Ok(Value::Str(String::new())),
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}

pub fn catalog_view(products: Vec<Product>) -> AnyView {
    shell(view! { {product_list_view(HostCell::new(ProductListHost { products }))} }.into_any())
}

pub fn product_view(product: ProductDetail) -> AnyView {
    let selected_variant = product
        .variants
        .first()
        .map(|variant| variant.id.clone())
        .unwrap_or_default();
    shell(
        view! {
            {
                product_detail_view(HostCell::new(ProductDetailHost {
                    product,
                    selected_variant,
                }))
            }
        }
        .into_any(),
    )
}

pub fn cart_view() -> AnyView {
    shell(view! { {cart_page_view(HostCell::new(CartPageHost))} }.into_any())
}

pub fn discover_view() -> AnyView {
    shell(view! { {discover_page_view(HostCell::new(DiscoverPageHost))} }.into_any())
}

pub fn render_route(
    meta: &RouteMeta,
    site: &Site,
    body: AnyView,
) -> anyhow::Result<RenderedDocument> {
    let canonical = site.canonical(&meta.path);
    let title = meta.title.clone();
    let description = meta.description.clone();
    let document = Document::new(
        move || {
            view! {
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <ManagedTitle text=title />
                <ManagedMeta
                    head_key="meta:name:description"
                    name="description"
                    content=description
                />
                <ManagedLink head_key="link:canonical" rel="canonical" href=canonical />
            }
        },
        move || body,
    )
    .with_assets(&site.assets);
    Ok(document.render()?)
}


/// Renders a complete HTML document string for a route.
pub fn render_html(meta: &RouteMeta, site: &Site, body: AnyView) -> anyhow::Result<String> {
    Ok(render_route(meta, site, body)?.into_static_output())
}

pub fn catalog_page(site: &Site, products: Vec<Product>) -> anyhow::Result<String> {
    let meta = RouteMeta {
        path: "/".to_owned(),
        title: "Catalog · rustashop".to_owned(),
        description: "Browse seeded demo products from the Commerce API.".to_owned(),
    };
    render_html(&meta, site, catalog_view(products))
}

pub fn discover_page(site: &Site) -> anyhow::Result<String> {
    let meta = RouteMeta {
        path: "/discover".to_owned(),
        title: "Discover · rustashop".to_owned(),
        description: "Shop AI surface on the same commerce tools as MCP.".to_owned(),
    };
    render_html(&meta, site, discover_view())
}

pub fn cart_page(site: &Site) -> anyhow::Result<String> {
    let meta = RouteMeta {
        path: "/cart".to_owned(),
        title: "Cart · rustashop".to_owned(),
        description: "Review cart lines and quantities against the Commerce API.".to_owned(),
    };
    render_html(&meta, site, cart_view())
}

pub fn product_page(site: &Site, detail: ProductDetail) -> anyhow::Result<String> {
    let desc = detail
        .description
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Product detail from the Commerce API.".to_owned());
    let meta = RouteMeta {
        path: format!("/products/{}", detail.id),
        title: format!("{} · rustashop", detail.name),
        description: desc,
    };
    render_html(&meta, site, product_view(detail))
}
