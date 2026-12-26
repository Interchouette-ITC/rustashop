use std::collections::HashMap;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{Cart, CartLine};
use crate::cart::{CartCtx, use_cart};
use crate::checkout::{new_idempotency_key, validate_checkout_email};
use crate::head::HeadCtx;
use crate::order::{OrderCtx, use_order};
use crate::visual::{product_monogram, product_visual_class};

include!(concat!(env!("OUT_DIR"), "/rangular/cart_page_view.rs"));

/// Cart snapshot from the Commerce API (shared `cart_page` template).
#[component]
pub fn CartPage() -> impl IntoView {
    let cart_ctx = use_cart();
    let order_ctx = use_order();
    let head = HeadCtx::expect();
    let navigate = use_navigate();
    let checking_out = RwSignal::new(false);
    let page_error = RwSignal::new(None::<String>);
    let pending_nav = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        head.set_cart();
    });

    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            let _ = cart_ctx.refresh().await;
        });
    });

    Effect::new(move |_| {
        if let Some(path) = pending_nav.get() {
            navigate(&path, NavigateOptions::default());
            pending_nav.set(None);
        }
    });

    move || {
        let error = page_error.get().or_else(|| cart_ctx.error.get());
        cart_page_view(HostCell::new(CartPageHost {
            cart: cart_ctx.cart.get(),
            busy: cart_ctx.busy.get(),
            checking_out: checking_out.get(),
            error,
            cart_ctx,
            order_ctx,
            checking_out_sig: checking_out,
            page_error,
            pending_nav,
        }))
    }
}

struct CartPageHost {
    cart: Option<Cart>,
    busy: bool,
    checking_out: bool,
    error: Option<String>,
    cart_ctx: CartCtx,
    order_ctx: OrderCtx,
    checking_out_sig: RwSignal<bool>,
    page_error: RwSignal<Option<String>>,
    pending_nav: RwSignal<Option<String>>,
}

impl CartPageHost {
    fn lines_map(&self) -> HashMap<&str, &CartLine> {
        self.cart.as_ref().map_or_default(|cart| {
            cart.lines
                .iter()
                .map(|line| (line.id.as_str(), line))
                .collect()
        })
    }

    fn line_str(&self, id: &str, field: fn(&CartLine) -> String) -> Value {
        Value::Str(self.lines_map().get(id).map_or_default(|line| field(line)))
    }

    fn spawn_line_mut(
        &self,
        op: impl std::future::Future<Output = Result<Cart, String>> + 'static,
    ) {
        let page_error = self.page_error;
        leptos::task::spawn_local(async move {
            if let Err(err) = op.await {
                page_error.set(Some(err));
            }
        });
    }
}

impl Host for CartPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        let cart = self.cart.as_ref();
        let empty = cart.is_none_or(|cart| cart.lines.is_empty());
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.busy && cart.is_none())),
            "empty" => Some(Value::Bool(!self.busy && empty)),
            "hasLines" => Some(Value::Bool(!empty)),
            "busy" => Some(Value::Bool(self.busy)),
            "checkingOut" => Some(Value::Bool(self.checking_out)),
            "checkoutDisabled" => Some(Value::Bool(self.busy || self.checking_out)),
            "catalogHref" => Some(Value::Str("/".to_owned())),
            "cartTotal" => Some(Value::Str(cart.map_or_default(|cart| {
                format!("{} ({})", cart.items_total.display(), cart.currency_code())
            }))),
            "lineIds" => Some(Value::List(cart.map_or_default(|cart| {
                cart.lines
                    .iter()
                    .map(|line| Value::Str(line.id.clone()))
                    .collect()
            }))),
            _ => None,
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        match name {
            "lineName" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| line.product_name.clone()))
            }
            "lineSku" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| {
                    format!("{} / {}", line.variant_sku, line.variant_ref())
                }))
            }
            "lineQty" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(Value::Str(self.lines_map().get(id).map_or_else(
                    || "1".to_owned(),
                    |line| line.quantity.to_string(),
                )))
            }
            "lineUnit" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| line.unit_price.display()))
            }
            "lineMonogram" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| product_monogram(&line.product_name)))
            }
            "lineVisualClass" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| product_visual_class(&line.product_name)))
            }
            "incrementLine" => {
                let id = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let next = self
                    .lines_map()
                    .get(id.as_str())
                    .map_or(2, |line| line.quantity + 1);
                let cart_ctx = self.cart_ctx;
                self.spawn_line_mut(async move { cart_ctx.update_line(&id, next).await });
                Ok(Value::Unit)
            }
            "decrementLine" => {
                let id = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let next = self
                    .lines_map()
                    .get(id.as_str())
                    .map_or(1, |line| (line.quantity - 1).max(1));
                let cart_ctx = self.cart_ctx;
                self.spawn_line_mut(async move { cart_ctx.update_line(&id, next).await });
                Ok(Value::Unit)
            }
            "lineTotal" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(self.line_str(id, |line| line.line_total.display()))
            }
            "setQuantity" => Ok(self.call_set_quantity(args)),
            "remove" => Ok(self.call_remove(args)),
            "placeOrder" => Ok(self.call_place_order()),
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}

impl CartPageHost {
    fn call_set_quantity(&self, args: &[Value]) -> Value {
        let id = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let qty = args
            .get(1)
            .and_then(Value::as_str)
            .and_then(|raw| raw.parse::<i32>().ok())
            .unwrap_or(1)
            .max(1);
        let cart_ctx = self.cart_ctx;
        self.spawn_line_mut(async move { cart_ctx.update_line(&id, qty).await });
        Value::Unit
    }

    fn call_remove(&self, args: &[Value]) -> Value {
        let id = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let cart_ctx = self.cart_ctx;
        self.spawn_line_mut(async move { cart_ctx.remove_line(&id).await });
        Value::Unit
    }

    fn call_place_order(&self) -> Value {
        let cart_ctx = self.cart_ctx;
        let order_ctx = self.order_ctx;
        let checking_out_sig = self.checking_out_sig;
        let page_error = self.page_error;
        let pending_nav = self.pending_nav;
        checking_out_sig.set(true);
        page_error.set(None);
        leptos::task::spawn_local(async move {
            let result = async {
                let _ = validate_checkout_email("")?;
                let cart = cart_ctx.ensure_cart().await?;
                if cart.lines.is_empty() {
                    return Err("Cart is empty.".into());
                }
                let key = new_idempotency_key();
                crate::api::place_order(&cart.id, None, &key).await
            }
            .await;
            checking_out_sig.set(false);
            match result {
                Ok(order) => {
                    order_ctx.last.set(Some(order.clone()));
                    cart_ctx.clear_session();
                    pending_nav.set(Some(format!("/checkout/{}", order.id)));
                }
                Err(err) => page_error.set(Some(err)),
            }
        });
        Value::Unit
    }
}
