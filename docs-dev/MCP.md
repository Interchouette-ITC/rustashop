# Merchant MCP and WebMCP

rustashop exposes commerce tools to external agents (remote MCP) and, experimentally,
to in-tab browser agents (WebMCP). The commerce API stays on **Actix**. MCP Streamable
HTTP stays on an **Axum** sidecar (`rustashop-mcp`) because `rmcp`'s HTTP transport is
Tower-native.

## Surfaces

| Surface                   | URL merchants see                                          | Process                         | Auth                                                  |
| ------------------------- | ---------------------------------------------------------- | ------------------------------- | ----------------------------------------------------- |
| Shop remote MCP           | `https://shop.example/mcp` or `https://mcp.shop.example`   | `rustashop-mcp` HTTP            | Optional envelope bearer; shop tools hit public `/v1` |
| Admin remote MCP          | `https://admin.example/mcp` or `https://mcp.admin.example` | same binary (audience filter)   | Envelope bearer; admin tools forward bearer to Actix  |
| WebMCP (shop/admin pages) | Same-origin script + `/v1/webmcp/tools.json`               | Actix API serves catalog + shim | Session cookie + CSRF; experimental                   |

Path and subdomain are equivalent at the reverse proxy. Default recipe: path `/mcp`.

## Why a sidecar

- Isolates MCP protocol from commerce HTTP and WebSockets
- Supports stdio (Cursor) and HTTP without loading Actix in the agent process
- Matches the house MCP pattern (proxy API, do not link the API library)
- Independent restart and commit gates

## Run locally

```bash
make run-api
make run-mcp-http   # 127.0.0.1:8090/mcp
```

| Variable                     | Role                                                         |
| ---------------------------- | ------------------------------------------------------------ |
| `RUSTASHOP_API_BASE`         | Actix API base (default `http://127.0.0.1:8080`)             |
| `RUSTASHOP_MCP_ADDR`         | MCP listen (default `127.0.0.1:8090`)                        |
| `RUSTASHOP_MCP_AUDIENCE`     | `shop` \| `admin` \| `all` (default `all`)                   |
| `RUSTASHOP_MCP_REQUIRE_AUTH` | `1` to require `Authorization` on HTTP `/mcp`                |
| `RUSTASHOP_MCP_HTTP_TOKEN`   | When set, HTTP bearer must match (implies require auth)      |
| `RUSTASHOP_ADMIN_API_TOKEN`  | Fallback admin bearer for stdio / when request has no bearer |
| `RUSTASHOP_MCP_ALLOW_COMMIT` | `1` to allow `place_order` / `patch_order_status`            |
| `RUSTASHOP_ADMIN_API_PREFIX` | Opaque admin URI segment                                     |

## Reverse proxy (path)

```nginx
location /mcp/ {
  proxy_pass http://127.0.0.1:8090/mcp/;
  proxy_http_version 1.1;
  proxy_set_header Host $host;
  proxy_set_header Authorization $http_authorization;
  proxy_buffering off;
}
location = /mcp {
  proxy_pass http://127.0.0.1:8090/mcp;
  proxy_http_version 1.1;
  proxy_set_header Host $host;
  proxy_set_header Authorization $http_authorization;
  proxy_buffering off;
}
```

## Reverse proxy (subdomain)

Point `mcp.shop.example` at the same upstream (`http://127.0.0.1:8090`) and
serve `/mcp` on that host (or rewrite `/` → `/mcp` if you prefer a root mount).

## Cursor / Claude snippet

```json
{
  "mcpServers": {
    "rustashop": {
      "url": "http://127.0.0.1:8090/mcp"
    }
  }
}
```

For stdio: `make run-mcp` and point the client at the `rustashop-mcp` binary.

Production HTTP should set `RUSTASHOP_MCP_HTTP_TOKEN` (or `REQUIRE_AUTH`) and
send `Authorization: Bearer …`. Admin tools forward that bearer to Actix.

## WebMCP (experimental)

- Catalog: `GET /v1/webmcp/tools.json` (shop-scoped, WebMCP opt-in only)
- Shim: `GET /v1/webmcp.js`
- Status: W3C community draft; no-op when `modelContext` is missing
- Commit / admin tools stay off WebMCP by default

## Tool catalog

Stable names and effects: [AI-TOOLS.md](AI-TOOLS.md). Exposure flags
(`remote_mcp`, `webmcp`) live on each `ToolDescriptor` in `rustashop-domain`.

## Related

- [AI-NATIVE.md](AI-NATIVE.md) - product AI map
- Crate README: `crates/rustashop-mcp/README.md`
