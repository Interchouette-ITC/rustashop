use leptos::prelude::*;
use leptos_router::components::A;

use crate::head::HeadCtx;

/// Agents surface placeholder until Host-dialect AOT for `agents_page` lands.
#[component]
pub fn AgentsPage() -> impl IntoView {
    let head = HeadCtx::expect();

    Effect::new(move |_| {
        head.set_agents();
    });

    view! {
        <section class="admin__page" aria-labelledby="agents-heading">
            <h1 id="agents-heading" class="admin__title">"Agents"</h1>
            <p class="admin__tagline">
                "Operator AI tools and providers. Full panel AOT lands with the shared template rewrite."
            </p>
            <p class="admin__tagline">
                <A href="/sandbox">"Open Sandbox"</A>
            </p>
        </section>
    }
}
