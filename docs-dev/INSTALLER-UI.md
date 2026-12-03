# Installer UI choices

Recorded at install time (and/or env for local dev). No duplicate shop trees.

## Admin

| Choice   | Path             | Notes                       |
| -------- | ---------------- | --------------------------- |
| Angular  | `admin/angular`  | Full sample SPA             |
| Serenade | `admin/serenade` | SPA only (no SSG/Universal) |

## Shop

| Choice   | Path             | Notes                         |
| -------- | ---------------- | ----------------------------- |
| Angular  | `shops/angular`  | SPA                           |
| Serenade | `shops/serenade` | Then pick delivery mode below |

### Serenade shop mode (`RUSTASHOP_SHOP_MODE`)

| Value       | Meaning                                     | How to run                                      |
| ----------- | ------------------------------------------- | ----------------------------------------------- |
| `ssg`       | Build-time HTML into `shops/serenade/dist/` | `make shop-ssg` (API for product data at build) |
| `universal` | Request-time HTML from `rustashop-api`      | Trunk build + `make run-api-universal`          |

Bots get HTML in both modes. Browser loads wasm (CSR/hydrate). Only `rustashop-api` is the commerce backend.
