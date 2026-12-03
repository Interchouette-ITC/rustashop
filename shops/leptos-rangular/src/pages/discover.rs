use leptos::prelude::*;
use leptos_router::components::A;

use crate::api::{self, Product};
use crate::head::HeadCtx;

/// Discover surface: run catalog list via the Commerce API (Angular discover analog).
#[component]
pub fn DiscoverPage() -> impl IntoView {
    let head = HeadCtx::expect();
    let hits = RwSignal::new(Vec::<Product>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    Effect::new(move |_| {
        head.set_discover();
    });

    let run_list = move |_| {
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
    };

    view! {
        <section class="shop" aria-labelledby="discover-heading">
            <header class="shop__hero">
                <h1 id="discover-heading" class="shop__title">"Discover"</h1>
                <p class="shop__tagline">
                    "Run list_products through the Commerce API (same OpenAPI as the tool catalog)."
                </p>
            </header>
            {move || {
                error.get().map(|message| {
                    view! { <p class="shop__error" role="alert">{message}</p> }
                })
            }}
            <button
                type="button"
                class="shell__api-btn"
                prop:disabled=move || busy.get()
                on:click=run_list
            >
                {move || if busy.get() { "Listing…" } else { "List products" }}
            </button>
            {move || {
                let items = hits.get();
                (!items.is_empty()).then(|| view! {
                    <ul class="shop__catalog">
                        <For
                            each=move || items.clone()
                            key=|product| product.id.clone()
                            children=move |product| {
                                let href = format!("/products/{}", product.id);
                                view! {
                                    <li>
                                        <A href=href>{product.name}</A>
                                    </li>
                                }
                            }
                        />
                    </ul>
                })
            }}
        </section>
    }
}
