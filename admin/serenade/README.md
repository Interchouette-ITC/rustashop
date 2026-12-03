# Serenade admin (SPA)

Back-office Serenade host (`rangular` AOT + `serenade-view`). SPA only; no SSG/Universal.

```bash
# API on :8080 (RUSTASHOP_ADMIN_API_TOKEN set)
make run-api
make admin-serenade          # http://127.0.0.1:4251/
make admin-tauri             # same wasm in a Tauri window
```

Paste the same bearer as Angular admin. Screens: Orders (list + status PATCH), Products (list), Agents/Sandbox where AOT is wired.

API base defaults to `/api` (Trunk proxy) in the browser, or `http://127.0.0.1:8080` on non-http origins. Override with the bar or `sessionStorage` key `rs.adminApiBase`.

## Test / lint

```bash
make test-admin-serenade
make lint-admin-serenade
```

Angular admin (`make admin-angular`) remains the full sample.
