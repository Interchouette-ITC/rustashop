//! rustashop Leptos CSR admin (track B).

#![allow(clippy::empty_enums)]
#![allow(clippy::future_not_send)]

use leptos::mount::mount_to_body;
use leptos::prelude::*;

mod api;
mod app;
mod auth;
mod head;
mod money;
mod pages;
mod shell;
mod token;

fn main() {
    console_error_panic_hook::set_once();
    let head_ctx = head::HeadCtx::new();
    head::mount_document_head(head_ctx);
    mount_to_body(move || {
        head_ctx.provide();
        view! { <app::App /> }
    });
}
