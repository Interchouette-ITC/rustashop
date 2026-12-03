use leptos::prelude::*;
use leptos_router::components::A;

use crate::head::HeadCtx;

/// Sandbox surface placeholder until Host-dialect AOT for `sandbox_page` lands.
#[component]
pub fn SandboxPage() -> impl IntoView {
    let head = HeadCtx::expect();

    Effect::new(move |_| {
        head.set_sandbox();
    });

    view! {
        <section class="admin__page" aria-labelledby="sandbox-heading">
            <h1 id="sandbox-heading" class="admin__title">"Sandbox"</h1>
            <p class="admin__tagline">
                "Sandbox jobs and audit. Full panel AOT lands with the shared template rewrite."
            </p>
            <p class="admin__tagline">
                <A href="/agents">"Back to Agents"</A>
            </p>
        </section>
    }
}
