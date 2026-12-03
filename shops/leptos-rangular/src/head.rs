//! Client-managed document head for the shop CSR host.

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};
use serenade_view::ManagedHead;

mod head_aot {
    use leptos::prelude::*;

    include!(concat!(env!("OUT_DIR"), "/rangular/head_view.rs"));
}

/// Reactive document-head fields shared by the router and pages.
#[derive(Clone, Copy)]
pub struct HeadCtx {
    title: RwSignal<String>,
    description: RwSignal<String>,
    canonical: RwSignal<String>,
    social_image: RwSignal<String>,
    json_ld: RwSignal<String>,
}

impl HeadCtx {
    /// Default catalog head values used before the first route effect runs.
    #[must_use]
    pub fn new() -> Self {
        Self {
            title: RwSignal::new("Catalog · rustashop".to_owned()),
            description: RwSignal::new(
                "Browse seeded demo products from the Commerce API.".to_owned(),
            ),
            canonical: RwSignal::new("/".to_owned()),
            social_image: RwSignal::new(String::new()),
            json_ld: RwSignal::new("{}".to_owned()),
        }
    }

    /// Installs this context for descendants.
    pub fn provide(self) {
        provide_context(self);
    }

    /// Returns the head context from the current owner.
    #[must_use]
    pub fn expect() -> Self {
        expect_context::<Self>()
    }

    /// Sets catalog (home) metadata.
    pub fn set_catalog(self) {
        self.apply(
            "Catalog · rustashop",
            "Browse seeded demo products from the Commerce API.",
            "/",
            "",
            "{}",
        );
    }

    /// Sets product-detail metadata.
    pub fn set_product(self, name: &str, id: &str, description: Option<&str>) {
        let title = format!("{name} · rustashop");
        let desc = description
            .filter(|value| !value.is_empty())
            .unwrap_or("Product detail from the Commerce API.");
        let canonical = format!("/products/{id}");
        let json = serde_json::json!({
            "@context": "https://schema.org",
            "@type": "Product",
            "name": name,
            "description": desc,
            "url": canonical,
        })
        .to_string();
        self.apply(&title, desc, &canonical, "", &json);
    }

    /// Sets cart metadata.
    pub fn set_cart(self) {
        self.apply(
            "Cart · rustashop",
            "Review cart lines and quantities against the Commerce API.",
            "/cart",
            "",
            "{}",
        );
    }

    /// Sets checkout / order-placed metadata.
    pub fn set_checkout(self, order_id: &str) {
        self.apply(
            "Order · rustashop",
            "Order confirmation from the Commerce API.",
            &format!("/checkout/{order_id}"),
            "",
            "{}",
        );
    }

    /// Sets Discover metadata.
    pub fn set_discover(self) {
        self.apply(
            "Discover · rustashop",
            "Shop AI surface on the same commerce tools as MCP.",
            "/discover",
            "",
            "{}",
        );
    }

    fn apply(
        self,
        title: &str,
        description: &str,
        canonical: &str,
        social_image: &str,
        json_ld: &str,
    ) {
        self.title.set(title.to_owned());
        self.description.set(description.to_owned());
        self.canonical.set(canonical.to_owned());
        self.social_image.set(social_image.to_owned());
        self.json_ld.set(json_ld.to_owned());
    }
}

impl Default for HeadCtx {
    fn default() -> Self {
        Self::new()
    }
}

struct ShopHeadHost {
    ctx: HeadCtx,
}

impl Host for ShopHeadHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "route_title" => Some(Value::Str(self.ctx.title.get())),
            "route_description" => Some(Value::Str(self.ctx.description.get())),
            "route_canonical" => Some(Value::Str(self.ctx.canonical.get())),
            "route_social_image" => Some(Value::Str(self.ctx.social_image.get())),
            "json_ld" => Some(Value::Str(self.ctx.json_ld.get())),
            _ => None,
        }
    }

    fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, HostError> {
        Ok(Value::Unit)
    }
}

/// Mounts `ManagedHead` into `document.head` for the CSR shell.
pub fn mount_document_head(ctx: HeadCtx) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(head) = document.head() else {
        return;
    };
    let host = HostCell::new(ShopHeadHost { ctx });
    leptos::mount::mount_to(head.into(), move || {
        view! { <ManagedHead>{head_aot::head_view(host)}</ManagedHead> }
    })
    .forget();
}
