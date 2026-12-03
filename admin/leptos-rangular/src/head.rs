//! Client-managed document head for the admin CSR host.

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
}

impl HeadCtx {
    /// Default orders head values used before the first route effect runs.
    #[must_use]
    pub fn new() -> Self {
        Self {
            title: RwSignal::new("Orders · rustashop admin".to_owned()),
            description: RwSignal::new("Operator order list from the Commerce API.".to_owned()),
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

    /// Sets orders metadata.
    pub fn set_orders(self) {
        self.title.set("Orders · rustashop admin".to_owned());
        self.description
            .set("Operator order list from the Commerce API.".to_owned());
    }

    /// Sets products metadata.
    pub fn set_products(self) {
        self.title.set("Products · rustashop admin".to_owned());
        self.description
            .set("Operator catalog from the Commerce API.".to_owned());
    }

    /// Sets agents metadata.
    pub fn set_agents(self) {
        self.title.set("Agents · rustashop admin".to_owned());
        self.description
            .set("Operator agent tools and providers.".to_owned());
    }

    /// Sets sandbox metadata.
    pub fn set_sandbox(self) {
        self.title.set("Sandbox · rustashop admin".to_owned());
        self.description
            .set("Operator sandbox jobs and audit.".to_owned());
    }
}

impl Default for HeadCtx {
    fn default() -> Self {
        Self::new()
    }
}

struct AdminHeadHost {
    ctx: HeadCtx,
}

impl Host for AdminHeadHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "route_title" => Some(Value::Str(self.ctx.title.get())),
            "route_description" => Some(Value::Str(self.ctx.description.get())),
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
    let host = HostCell::new(AdminHeadHost { ctx });
    leptos::mount::mount_to(head.into(), move || {
        view! { <ManagedHead>{head_aot::head_view(host)}</ManagedHead> }
    })
    .forget();
}
