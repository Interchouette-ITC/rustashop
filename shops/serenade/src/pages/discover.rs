use std::collections::HashMap;

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, AiTool, Product};
use crate::head::HeadCtx;

include!(concat!(env!("OUT_DIR"), "/rangular/discover_page_view.rs"));

/// Discover surface (shared `discover_page` template).
#[component]
pub fn DiscoverPage() -> impl IntoView {
    let head = HeadCtx::expect();
    let hits = RwSignal::new(Vec::<Product>::new());
    let tools = RwSignal::new(Vec::<AiTool>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        head.set_discover();
    });

    Effect::new(move |_| {
        busy.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            match api::list_ai_tools().await {
                Ok(items) => tools.set(items),
                Err(err) => {
                    tools.set(Vec::new());
                    error.set(Some(err));
                }
            }
            busy.set(false);
        });
    });

    move || {
        discover_page_view(HostCell::new(DiscoverHost {
            hits: hits.get(),
            tools: tools.get(),
            busy: busy.get(),
            error: error.get(),
            hits_sig: hits,
            tools_sig: tools,
            busy_sig: busy,
            error_sig: error,
        }))
    }
}

struct DiscoverHost {
    hits: Vec<Product>,
    tools: Vec<AiTool>,
    busy: bool,
    error: Option<String>,
    hits_sig: RwSignal<Vec<Product>>,
    tools_sig: RwSignal<Vec<AiTool>>,
    busy_sig: RwSignal<bool>,
    error_sig: RwSignal<Option<String>>,
}

impl DiscoverHost {
    fn hit_map(&self) -> HashMap<&str, &Product> {
        self.hits
            .iter()
            .map(|product| (product.id.as_str(), product))
            .collect()
    }

    fn tool_map(&self) -> HashMap<&str, &AiTool> {
        self.tools
            .iter()
            .map(|tool| (tool.name.as_str(), tool))
            .collect()
    }

    fn tool_str(&self, key: &str, field: fn(&AiTool) -> String) -> Value {
        Value::Str(self.tool_map().get(key).map_or_default(|tool| field(tool)))
    }
}

impl Host for DiscoverHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "busy" => Some(Value::Bool(self.busy)),
            "hasHits" => Some(Value::Bool(!self.hits.is_empty())),
            "hitIds" => Some(Value::List(
                self.hits
                    .iter()
                    .map(|product| Value::Str(product.id.clone()))
                    .collect(),
            )),
            "emptyTools" => Some(Value::Bool(self.tools.is_empty())),
            "toolNames" => Some(Value::List(
                self.tools
                    .iter()
                    .map(|tool| Value::Str(tool.name.clone()))
                    .collect(),
            )),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        match name {
            "hitHref" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(Value::Str(format!("/products/{id}")))
            }
            "hitName" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(Value::Str(
                    self.hit_map()
                        .get(id)
                        .map_or_default(|product| product.name.clone()),
                ))
            }
            "toolSummary" => {
                let key = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.tool_str(key, |tool| tool.summary.clone()))
            }
            "toolEffect" => {
                let key = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.tool_str(key, |tool| tool.effect.clone()))
            }
            "toolApprove" => {
                let key = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.tool_str(key, |tool| {
                    if tool.human_approve_for_autonomous {
                        "yes".to_owned()
                    } else {
                        "no".to_owned()
                    }
                }))
            }
            "toolOpenapi" => {
                let key = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.tool_str(key, |tool| {
                    format!("{} {}", tool.method, tool.openapi_path)
                }))
            }
            "runListProducts" => {
                let hits = self.hits_sig;
                let busy = self.busy_sig;
                let error = self.error_sig;
                busy.set(true);
                error.set(None);
                leptos::task::spawn_local(async move {
                    match api::list_products().await {
                        Ok(body) => {
                            hits.set(body.items.into_iter().filter(Product::is_listed).collect());
                        }
                        Err(err) => {
                            hits.set(Vec::new());
                            error.set(Some(err));
                        }
                    }
                    busy.set(false);
                });
                Ok(Value::Unit)
            }
            "reloadTools" => {
                let tools = self.tools_sig;
                let busy = self.busy_sig;
                let error = self.error_sig;
                busy.set(true);
                error.set(None);
                leptos::task::spawn_local(async move {
                    match api::list_ai_tools().await {
                        Ok(items) => tools.set(items),
                        Err(err) => {
                            tools.set(Vec::new());
                            error.set(Some(err));
                        }
                    }
                    busy.set(false);
                });
                Ok(Value::Unit)
            }
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}
