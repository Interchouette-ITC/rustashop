//! Commerce AI tool catalog shared by MCP and in-app agent UIs.
//!
//! Tools are host-mediated: no SQL-from-prompt, integer money only, and
//! commit-class effects require stronger policy than cart draft writes.

use serde::Serialize;

/// Who may invoke the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolScope {
    /// Customer / shop session surface (catalog, cart, checkout).
    Shop,
    /// Operator surface (admin bearer + opaque URI prefix).
    Admin,
}

/// Side effect class for policy gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolEffect {
    /// Pure read of commerce state.
    Read,
    /// Mutates draft session state (open cart lines). Not payment capture.
    DraftWrite,
    /// Places an order or changes order lifecycle; host-authorized commit.
    Commit,
}

/// Which agent protocol surfaces may advertise this tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ToolExposure {
    /// Remote MCP (stdio / Streamable HTTP `/mcp`).
    pub remote_mcp: bool,
    /// Browser `WebMCP` (session + CSRF; experimental).
    pub webmcp: bool,
}

impl ToolExposure {
    /// Remote MCP and `WebMCP`.
    pub const BOTH: Self = Self {
        remote_mcp: true,
        webmcp: true,
    };

    /// Remote MCP only (typical for commit / admin).
    pub const REMOTE_ONLY: Self = Self {
        remote_mcp: true,
        webmcp: false,
    };
}

/// One callable tool shared by MCP and in-app agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ToolDescriptor {
    /// Stable MCP / agent function name (`snake_case`).
    pub name: &'static str,
    /// One-line capability summary.
    pub summary: &'static str,
    /// Matching `OpenAPI` path template.
    pub openapi_path: &'static str,
    /// HTTP method for the commerce route.
    pub method: &'static str,
    /// Shop vs admin authz class.
    pub scope: ToolScope,
    /// Read / draft write / commit.
    pub effect: ToolEffect,
    /// Autonomous agents must not run this without human or strict policy approve.
    pub human_approve_for_autonomous: bool,
    /// Remote MCP / `WebMCP` opt-in flags.
    pub exposure: ToolExposure,
}

impl ToolDescriptor {
    /// Whether `WebMCP` may advertise this tool.
    #[must_use]
    pub const fn webmcp(&self) -> bool {
        self.exposure.webmcp
    }
}

macro_rules! tool {
    (
        $name:literal, $summary:literal, $path:literal, $method:literal,
        $scope:expr, $effect:expr, $approve:expr, $exposure:expr
    ) => {
        ToolDescriptor {
            name: $name,
            summary: $summary,
            openapi_path: $path,
            method: $method,
            scope: $scope,
            effect: $effect,
            human_approve_for_autonomous: $approve,
            exposure: $exposure,
        }
    };
}

/// v0 tool catalog (catalog, cart, checkout, admin order/product reads + status).
pub const TOOLS: &[ToolDescriptor] = &[
    tool!(
        "list_products",
        "List enabled catalog products with optional pagination",
        "/v1/products",
        "GET",
        ToolScope::Shop,
        ToolEffect::Read,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "get_product",
        "Fetch one product and its variants by id",
        "/v1/products/{id}",
        "GET",
        ToolScope::Shop,
        ToolEffect::Read,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "create_cart",
        "Create an open cart (optional ISO currency, default EUR)",
        "/v1/carts",
        "POST",
        ToolScope::Shop,
        ToolEffect::DraftWrite,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "get_cart",
        "Read a cart by id including line totals",
        "/v1/carts/{id}",
        "GET",
        ToolScope::Shop,
        ToolEffect::Read,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "add_cart_line",
        "Add or merge a variant line on an open cart",
        "/v1/carts/{id}/lines",
        "POST",
        ToolScope::Shop,
        ToolEffect::DraftWrite,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "update_cart_line",
        "Change quantity on an existing cart line",
        "/v1/carts/{id}/lines/{line_id}",
        "PATCH",
        ToolScope::Shop,
        ToolEffect::DraftWrite,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "delete_cart_line",
        "Remove a line from an open cart",
        "/v1/carts/{id}/lines/{line_id}",
        "DELETE",
        ToolScope::Shop,
        ToolEffect::DraftWrite,
        false,
        ToolExposure::BOTH
    ),
    tool!(
        "place_order",
        "Checkout a cart into a placed order (idempotent)",
        "/v1/checkout",
        "POST",
        ToolScope::Shop,
        ToolEffect::Commit,
        true,
        ToolExposure::REMOTE_ONLY
    ),
    tool!(
        "list_admin_products",
        "List products for operators (admin bearer)",
        "/v1/{admin_api_prefix}/products",
        "GET",
        ToolScope::Admin,
        ToolEffect::Read,
        false,
        ToolExposure::REMOTE_ONLY
    ),
    tool!(
        "list_admin_orders",
        "List orders for operators (admin bearer)",
        "/v1/{admin_api_prefix}/orders",
        "GET",
        ToolScope::Admin,
        ToolEffect::Read,
        false,
        ToolExposure::REMOTE_ONLY
    ),
    tool!(
        "patch_order_status",
        "Update order lifecycle status (admin bearer)",
        "/v1/{admin_api_prefix}/orders/{id}",
        "PATCH",
        ToolScope::Admin,
        ToolEffect::Commit,
        true,
        ToolExposure::REMOTE_ONLY
    ),
];

/// Looks up a tool by stable name.
#[must_use]
pub fn tool_by_name(name: &str) -> Option<&'static ToolDescriptor> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// Tools opted into remote MCP, optionally filtered by scope.
#[must_use]
pub fn tools_for_remote_mcp(scope: Option<ToolScope>) -> Vec<&'static ToolDescriptor> {
    TOOLS
        .iter()
        .filter(|tool| tool.exposure.remote_mcp)
        .filter(|tool| scope.is_none_or(|s| tool.scope == s))
        .collect()
}

/// Tools opted into `WebMCP` (browser), optionally filtered by scope.
#[must_use]
pub fn tools_for_webmcp(scope: Option<ToolScope>) -> Vec<&'static ToolDescriptor> {
    TOOLS
        .iter()
        .filter(|tool| tool.exposure.webmcp)
        .filter(|tool| scope.is_none_or(|s| tool.scope == s))
        .collect()
}

/// Serializes the tool catalog for MCP `list_tools` / agent discovery.
///
/// # Errors
///
/// Returns [`serde_json::Error`] when serialization fails.
pub fn tools_catalog_json() -> Result<serde_json::Value, serde_json::Error> {
    serde_json::to_value(TOOLS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lookup_and_json() {
        assert!(tool_by_name("list_admin_products").is_some());
        assert!(tool_by_name("missing").is_none());
        let value = tools_catalog_json().expect("catalog json");
        assert_eq!(value.as_array().expect("array").len(), TOOLS.len());
    }

    #[test]
    fn exposure_filters() {
        let remote = tools_for_remote_mcp(None);
        assert_eq!(remote.len(), TOOLS.len());
        let web_shop = tools_for_webmcp(Some(ToolScope::Shop));
        assert!(web_shop.iter().any(|t| t.name == "list_products"));
        assert!(
            web_shop
                .iter()
                .all(|t| t.scope == ToolScope::Shop && t.webmcp())
        );
        assert!(tool_by_name("place_order").is_some_and(|t| !t.exposure.webmcp));
    }
}
