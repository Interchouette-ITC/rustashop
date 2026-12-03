# Templates

Designer-owned HTML/SCSS. Hosts only emit adapters; they do not own markup.

## Template kind (do not mix)

| Kind      | Path                    | Hosts     | Purpose              |
| --------- | ----------------------- | --------- | -------------------- |
| **shop**  | `templates/shop/<id>/`  | `shops/*` | Customer storefront  |
| **admin** | `templates/admin/<id>/` | `admin/*` | Operator back-office |

Each package declares `rustashop.templateKind` in `package.json` (`"shop"` or `"admin"`).
Emit scripts refuse to run when the kind does not match the host.

Default ids today: `shop/default`, `admin/default`. Template **id** is renameable later;
**kind** is the stable split (same idea as keeping admin URL renameable separately).

## Packages

| Path                      | npm                                 | Cargo                              |
| ------------------------- | ----------------------------------- | ---------------------------------- |
| `templates/shop/default`  | `@rustashop/template-shop-default`  | `rustashop-template-shop-default`  |
| `templates/admin/default` | `@rustashop/template-admin-default` | `rustashop-template-admin-default` |

Shop and admin Cargo template crates are path-deps for the Leptos hosts (`shops/leptos-rangular`, `admin/leptos-rangular`) as well as inputs for Angular emit. Both kinds own `head.html` for client-managed document head on track B (`rangular-build` + ManagedHead).

Do not put admin panels under `templates/shop/`, or shop chrome under `templates/admin/`.
