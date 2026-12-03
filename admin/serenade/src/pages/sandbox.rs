use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::head::HeadCtx;

include!(concat!(env!("OUT_DIR"), "/rangular/sandbox_page_view.rs"));

/// Sandbox surface via shared `sandbox_page` Host template.
#[component]
pub fn SandboxPage() -> impl IntoView {
    let head = HeadCtx::expect();

    Effect::new(move |_| {
        head.set_sandbox();
    });

    move || sandbox_page_view(HostCell::new(SandboxPageHost))
}

struct SandboxPageHost;

impl Host for SandboxPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "tagline" => Some(Value::Str(
                "Sandbox jobs and audit. Full panel grows with the shared template.".to_owned(),
            )),
            "agentsHref" => Some(Value::Str("/agents".to_owned())),
            _ => None,
        }
    }

    fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, HostError> {
        Ok(Value::Unit)
    }
}
