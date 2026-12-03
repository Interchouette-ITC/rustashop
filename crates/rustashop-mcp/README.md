# rustashop-mcp

Rust **rmcp** server for commerce tools. Shares the `TOOLS` catalog with in-app
agents and proxies calls to the Actix commerce API (`rustashop-api`).

See [docs-dev/MCP.md](../../docs-dev/MCP.md) for merchant URLs, auth, WebMCP, and
reverse-proxy recipes.

## Transports

| Mode | How | Use |
| --- | --- | --- |
| **stdio (host)** | `make run-mcp` | MCP over stdin/stdout |
| **HTTP (host)** | `make run-mcp-http` | Streamable HTTP on **8090** via `serenade-http-axum` → `/mcp` and `/admin/mcp` |

```bash
make run-api
make run-mcp-http
```

## Env

| Var | Default | Role |
| --- | --- | --- |
| `RUSTASHOP_API_BASE` | `http://127.0.0.1:8080` | Commerce API base |
| `MCP_HTTP` | unset | Force HTTP transport |
| `RUSTASHOP_MCP_ADDR` | `127.0.0.1:8090` | HTTP listen |
| `RUSTASHOP_MCP_AUDIENCE` | `all` | `shop` \| `admin` \| `all` |
| `RUSTASHOP_MCP_REQUIRE_AUTH` | unset | Require `Authorization` on HTTP |
| `RUSTASHOP_MCP_HTTP_TOKEN` | unset | Exact HTTP bearer (implies require auth) |
| `RUSTASHOP_MCP_ALLOW_COMMIT` | unset | Allow `place_order` / `patch_order_status` |
| `RUSTASHOP_ADMIN_API_TOKEN` | unset | Fallback admin bearer (stdio / no request bearer) |
| `RUSTASHOP_ADMIN_API_PREFIX` | `admin` | Opaque admin URI segment |

HTTP paths: `/mcp`, `/mcp/`, `/admin/mcp`, `/admin/mcp/` (alias). Request
`Authorization` is forwarded to Actix for admin tools when present.

Tool names and effects: [docs-dev/AI-TOOLS.md](../../docs-dev/AI-TOOLS.md).
