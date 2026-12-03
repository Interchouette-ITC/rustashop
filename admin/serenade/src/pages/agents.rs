use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::head::HeadCtx;

include!(concat!(env!("OUT_DIR"), "/rangular/agents_page_view.rs"));

/// Agents surface via shared `agents_page` Host template.
#[component]
pub fn AgentsPage() -> impl IntoView {
    let head = HeadCtx::expect();

    Effect::new(move |_| {
        head.set_agents();
    });

    move || agents_page_view(HostCell::new(AgentsPageHost))
}

struct AgentsPageHost;

impl Host for AgentsPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "tagline" => Some(Value::Str(
                "Operator AI tools, MCP connect, and providers. Shared template with the Angular admin."
                    .to_owned(),
            )),
            "sandboxHref" => Some(Value::Str("/sandbox".to_owned())),
            "mcpUrl" => Some(Value::Str("http://127.0.0.1:8090/mcp".to_owned())),
            "mcpSnippet" => Some(Value::Str(
                r#"{
  "mcpServers": {
    "rustashop": {
      "url": "http://127.0.0.1:8090/mcp"
    }
  }
}"#
                .to_owned(),
            )),
            _ => None,
        }
    }

    fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, HostError> {
        Ok(Value::Unit)
    }
}
