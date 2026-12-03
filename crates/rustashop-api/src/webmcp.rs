//! Experimental `WebMCP` catalog and browser shim (shop scope).
//!
//! Opt-in tools only (`ToolExposure.webmcp`). No-op in browsers without
//! `modelContext`. See `docs-dev/MCP.md`.

use rustashop_domain::{ToolScope, tools_for_webmcp};
use serde::Serialize;
use serenade_http::Response;
use serenade_mcp::{SafetyHints, safety_hints_for_method, webmcp_script_source};
use utoipa::ToSchema;

use crate::error::json_response;

/// Conventional paths served by the commerce API.
pub const WEBMCP_TOOLS_PATH: &str = "/v1/webmcp/tools.json";
/// Browser shim path.
pub const WEBMCP_JS_PATH: &str = "/v1/webmcp.js";

/// One `WebMCP` tool row for `tools.json`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WebMcpToolResponse {
    /// Stable tool name.
    pub name: String,
    /// Description.
    pub description: String,
    /// HTTP method.
    pub method: String,
    /// Path template (commerce API).
    pub path: String,
    /// MCP safety annotations.
    pub annotations: WebMcpAnnotations,
    /// Empty object schema placeholder (agents fill query/body as needed).
    #[serde(rename = "inputSchema")]
    pub input_schema: serde_json::Value,
}

/// Safety hints for `WebMCP` clients.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WebMcpAnnotations {
    /// Read-only hint.
    #[serde(rename = "readOnlyHint")]
    pub read_only_hint: bool,
    /// Destructive hint.
    #[serde(rename = "destructiveHint")]
    pub destructive_hint: bool,
    /// Consequential hint.
    #[serde(rename = "consequentialHint")]
    pub consequential_hint: bool,
}

impl From<SafetyHints> for WebMcpAnnotations {
    fn from(hints: SafetyHints) -> Self {
        Self {
            read_only_hint: hints.read_only_hint,
            destructive_hint: hints.destructive_hint,
            consequential_hint: hints.consequential_hint,
        }
    }
}

/// Builds the shop `WebMCP` catalog.
#[must_use]
pub fn shop_webmcp_tools() -> Vec<WebMcpToolResponse> {
    tools_for_webmcp(Some(ToolScope::Shop))
        .into_iter()
        .map(|tool| {
            let hints = safety_hints_for_method(tool.method);
            WebMcpToolResponse {
                name: tool.name.to_owned(),
                description: tool.summary.to_owned(),
                method: tool.method.to_owned(),
                path: tool.openapi_path.to_owned(),
                annotations: WebMcpAnnotations::from(hints),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "object" },
                        "query": { "type": "object" },
                        "body": { "type": "object" }
                    }
                }),
            }
        })
        .collect()
}

/// `GET /v1/webmcp/tools.json`.
#[must_use]
pub fn webmcp_tools_response() -> Response {
    let mut response = json_response(200, &shop_webmcp_tools());
    response = response.with_header("cache-control", "private, no-cache");
    response = response.with_header("x-robots-tag", "noindex");
    response
}

/// `GET /v1/webmcp.js` - Serenade shim pointed at shop tools.json.
#[must_use]
pub fn webmcp_js_response() -> Response {
    let body = webmcp_script_source(WEBMCP_TOOLS_PATH);
    Response::new(200)
        .with_header("content-type", "application/javascript; charset=utf-8")
        .with_header("cache-control", "private, no-cache")
        .with_body(body.into_bytes())
}

/// `GET /v1/webmcp/tools.json` `OpenAPI` stub.
#[utoipa::path(
    get,
    path = "/v1/webmcp/tools.json",
    tag = "webmcp",
    responses(
        (status = 200, description = "Shop WebMCP tool catalog (experimental)", body = [WebMcpToolResponse])
    )
)]
#[allow(clippy::missing_const_for_fn)]
pub fn list_webmcp_tools() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_catalog_excludes_commit_and_admin() {
        let tools = shop_webmcp_tools();
        assert!(!tools.is_empty());
        assert!(tools.iter().all(|t| t.path.starts_with("/v1/")));
        assert!(!tools.iter().any(|t| t.name == "place_order"));
        assert!(!tools.iter().any(|t| t.name == "list_admin_orders"));
        assert!(tools.iter().any(|t| t.name == "list_products"));
        list_webmcp_tools();
    }

    #[test]
    fn js_mentions_tools_path() {
        let resp = webmcp_js_response();
        assert_eq!(resp.status(), 200);
        let body = std::str::from_utf8(resp.body()).expect("utf8");
        assert!(body.contains(WEBMCP_TOOLS_PATH));
    }

    #[test]
    fn tools_json_response_headers() {
        let resp = webmcp_tools_response();
        assert_eq!(resp.status(), 200);
        assert_eq!(
            resp.headers().get("cache-control"),
            Some("private, no-cache")
        );
        assert_eq!(resp.headers().get("x-robots-tag"), Some("noindex"));
        let body = std::str::from_utf8(resp.body()).expect("utf8");
        assert!(body.contains("list_products"));
    }
}
