use std::collections::HashMap;

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, ORDER_STATUSES, Order};
use crate::head::HeadCtx;
use crate::token::{TokenCtx, use_token};

include!(concat!(env!("OUT_DIR"), "/rangular/orders_page_view.rs"));

/// Orders list + status PATCH via shared `orders_page` Host template.
#[component]
pub fn OrdersPage() -> impl IntoView {
    let tokens = use_token();
    let head = HeadCtx::expect();
    let orders = RwSignal::new(Vec::<Order>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        head.set_orders();
    });

    Effect::new(move |_| {
        let _ = tokens.token.get();
        spawn_reload(tokens, orders, busy, error);
    });

    move || {
        orders_page_view(HostCell::new(OrdersPageHost {
            orders: orders.get(),
            busy: busy.get(),
            error: error.get(),
            has_token: tokens.has_token(),
            tokens,
            orders_sig: orders,
            busy_sig: busy,
            error_sig: error,
        }))
    }
}

fn spawn_reload(
    tokens: TokenCtx,
    orders: RwSignal<Vec<Order>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
) {
    let token = tokens.token.get();
    if token.is_empty() {
        orders.set(Vec::new());
        error.set(None);
        return;
    }
    busy.set(true);
    error.set(None);
    leptos::task::spawn_local(async move {
        match api::list_orders(&token).await {
            Ok(items) => orders.set(items),
            Err(msg) => {
                error.set(Some(msg));
                orders.set(Vec::new());
            }
        }
        busy.set(false);
    });
}

struct OrdersPageHost {
    orders: Vec<Order>,
    busy: bool,
    error: Option<String>,
    has_token: bool,
    tokens: TokenCtx,
    orders_sig: RwSignal<Vec<Order>>,
    busy_sig: RwSignal<bool>,
    error_sig: RwSignal<Option<String>>,
}

impl OrdersPageHost {
    fn orders_map(&self) -> HashMap<&str, &Order> {
        self.orders
            .iter()
            .map(|order| (order.id.as_str(), order))
            .collect()
    }

    fn order_str(&self, id: &str, field: fn(&Order) -> String) -> Value {
        Value::Str(
            self.orders_map()
                .get(id)
                .map_or_default(|order| field(order)),
        )
    }
}

impl Host for OrdersPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        let empty = self.orders.is_empty();
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.busy && empty && self.has_token)),
            "needsToken" => Some(Value::Bool(!self.has_token)),
            "empty" => Some(Value::Bool(self.has_token && !self.busy && empty)),
            "hasOrders" => Some(Value::Bool(self.has_token && !empty)),
            "busy" => Some(Value::Bool(self.busy)),
            "orderIds" => Some(Value::List(
                self.orders
                    .iter()
                    .map(|order| Value::Str(order.id.clone()))
                    .collect(),
            )),
            "statuses" => Some(Value::List(
                ORDER_STATUSES
                    .iter()
                    .map(|status| Value::Str((*status).to_owned()))
                    .collect(),
            )),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        match name {
            "orderNumber" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.order_str(id, |order| order.number.clone()))
            }
            "orderState" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.order_str(id, |order| order.state.clone()))
            }
            "orderTotal" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.order_str(id, |order| order.total.display()))
            }
            "reload" => {
                spawn_reload(
                    self.tokens,
                    self.orders_sig,
                    self.busy_sig,
                    self.error_sig,
                );
                Ok(Value::Unit)
            }
            "setStatus" => Ok(self.call_set_status(args)),
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}

impl OrdersPageHost {
    fn call_set_status(&self, args: &[Value]) -> Value {
        let id = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let status = args
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if id.is_empty() || status.is_empty() {
            return Value::Unit;
        }
        if self
            .orders_map()
            .get(id.as_str())
            .is_some_and(|order| order.state == status)
        {
            return Value::Unit;
        }
        let token = self.tokens.token.get();
        if token.is_empty() {
            return Value::Unit;
        }
        let orders_sig = self.orders_sig;
        let busy_sig = self.busy_sig;
        let error_sig = self.error_sig;
        let tokens = self.tokens;
        busy_sig.set(true);
        error_sig.set(None);
        leptos::task::spawn_local(async move {
            match api::patch_order_status(&token, &id, &status).await {
                Ok(updated) => {
                    orders_sig.update(|rows| {
                        for row in rows.iter_mut() {
                            if row.id == updated.id {
                                *row = updated.clone();
                            }
                        }
                    });
                }
                Err(msg) => {
                    error_sig.set(Some(msg));
                    spawn_reload(tokens, orders_sig, busy_sig, error_sig);
                    return;
                }
            }
            busy_sig.set(false);
        });
        Value::Unit
    }
}
