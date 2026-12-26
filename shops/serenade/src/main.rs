//! rustashop Leptos shop (CSR).

#![recursion_limit = "256"]
// Leptos `#[component]` TypedBuilder emits empty marker enums; nursery lint.
#![allow(clippy::empty_enums)]
// gloo-net / browser futures are not Send; CSR only.
#![allow(clippy::future_not_send)]

use leptos::mount::mount_to_body;
use leptos::prelude::*;

mod api;
mod app;
mod cart;
mod cart_ws;
mod checkout;
mod head;
mod order;
mod pages;
mod shell;
mod visual;

fn main() {
    console_error_panic_hook::set_once();
    let head_ctx = head::HeadCtx::new();
    head::mount_document_head(head_ctx);
    mount_to_body(move || {
        head_ctx.provide();
        view! { <app::App /> }
    });
}
