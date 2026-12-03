# Serenade shop

Front-office Serenade host (`rangular` AOT + `serenade-view`). Product modes: **ssg** | **universal** (`RUSTASHOP_SHOP_MODE`).

```bash
make run-api                 # :8080
make shop-serenade           # Trunk UI on :4181 (dev); proxies /api → API
make shop-ssg                # SSG: Trunk dist + prerender HTML
# universal: rustashop-api with RUSTASHOP_SHOP_MODE=universal (HTML + assets on :8080)
make shop-tauri              # same wasm in a Tauri window
```

Routes: `/` catalog, `/products/:id` add-to-cart, `/cart`, `/checkout`, `/discover`.
Cart id key `rs.cartId` matches the Angular shop (same browser = shared cart).
Shared markup: `templates/shop/default`.

API base defaults to `/api` (Trunk proxy) in the browser, or `http://127.0.0.1:8080` on non-http origins. Override with the shell bar or `sessionStorage` key `rs.shopApiBase`.
