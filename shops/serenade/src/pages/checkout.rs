use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::Order;
use crate::head::HeadCtx;
use crate::order::use_order;

include!(concat!(env!("OUT_DIR"), "/rangular/checkout_page_view.rs"));

/// Order confirmation after `POST /v1/checkout` (shared `checkout_page` template).
#[component]
pub fn CheckoutPage() -> impl IntoView {
    let params = use_params_map();
    let order_ctx = use_order();
    let head = HeadCtx::expect();

    Effect::new(move |_| {
        let order_id = params.with(|p| p.get("orderId").unwrap_or_default());
        head.set_checkout(&order_id);
    });

    move || {
        let order_id = params.with(|p| p.get("orderId"));
        let stored = order_ctx.last.get();
        let matched = stored.filter(|order| order_id.as_ref().is_none_or(|id| id == &order.id));
        checkout_page_view(HostCell::new(CheckoutHost::from_order(matched)))
    }
}

struct CheckoutHost {
    missing: bool,
    order_id: String,
    order_number: String,
    order_state: String,
    payment_status: String,
    order_total: String,
    line_summary: String,
}

impl CheckoutHost {
    fn from_order(order: Option<Order>) -> Self {
        match order {
            None => Self {
                missing: true,
                order_id: String::new(),
                order_number: String::new(),
                order_state: String::new(),
                payment_status: String::new(),
                order_total: String::new(),
                line_summary: String::new(),
            },
            Some(order) => {
                let line_count = order.lines.len();
                let line_summary = match order.lines.first() {
                    Some(line) => format!(
                        "Lines: {line_count} · Items total: {} · First {}: {} ({}) · qty {} · unit {} · line {}",
                        order.items_total.display(),
                        line.id,
                        line.product_name,
                        line.variant_sku,
                        line.quantity,
                        line.unit_price.display(),
                        line.line_total.display(),
                    ),
                    None => format!(
                        "Lines: 0 · Items total: {} · Currency: {}",
                        order.items_total.display(),
                        order.currency
                    ),
                };
                Self {
                    missing: false,
                    order_id: order.id,
                    order_number: order.number,
                    order_state: order.state,
                    payment_status: order.payment_status,
                    order_total: order.total.display(),
                    line_summary,
                }
            }
        }
    }
}

impl Host for CheckoutHost {
    fn get(&self, name: &str) -> Option<Value> {
        match name {
            "missing" => Some(Value::Bool(self.missing)),
            "orderId" => Some(Value::Str(self.order_id.clone())),
            "orderNumber" => Some(Value::Str(self.order_number.clone())),
            "orderState" => Some(Value::Str(self.order_state.clone())),
            "paymentStatus" => Some(Value::Str(self.payment_status.clone())),
            "orderTotal" => Some(Value::Str(self.order_total.clone())),
            "lineSummary" => Some(Value::Str(self.line_summary.clone())),
            "cartHref" => Some(Value::Str("/cart".to_owned())),
            "catalogHref" => Some(Value::Str("/".to_owned())),
            _ => None,
        }
    }

    fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, HostError> {
        Ok(Value::Unit)
    }
}
