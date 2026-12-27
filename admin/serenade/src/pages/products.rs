use std::collections::HashMap;

use leptos::prelude::*;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{
    self, Category, CreateCategoryBody, CreateProductBody, CreateVariantBody, PatchCategoryBody, PatchProductBody, Product,
    ProductVariant, UpsertVariantBody,
};
use crate::head::HeadCtx;
use crate::token::{TokenCtx, use_token};

include!(concat!(env!("OUT_DIR"), "/rangular/products_page_view.rs"));

#[derive(Clone, Debug)]
struct VariantDraft {
    key: String,
    id: Option<String>,
    sku: String,
    name: String,
    price_text: String,
    currency: String,
    stock_text: String,
}

impl VariantDraft {
    fn blank(key: String) -> Self {
        Self {
            key,
            id: None,
            sku: String::new(),
            name: String::new(),
            price_text: String::new(),
            currency: "EUR".to_owned(),
            stock_text: "0".to_owned(),
        }
    }

    fn from_variant(variant: &ProductVariant) -> Self {
        Self {
            key: variant.id.clone(),
            id: Some(variant.id.clone()),
            sku: variant.sku.clone(),
            name: variant.name.clone().unwrap_or_default(),
            price_text: format_minor_to_price(variant.price.amount_minor),
            currency: variant.price.currency.clone(),
            stock_text: variant.stock_quantity.to_string(),
        }
    }
}

fn parse_price_to_minor(raw: &str) -> Option<i64> {
    let cleaned = raw.trim().replace(',', ".");
    if cleaned.is_empty() {
        return None;
    }
    let mut parts = cleaned.splitn(2, '.');
    let whole_str = parts.next()?;
    if whole_str.is_empty() || !whole_str.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let frac_str = parts.next().unwrap_or("");
    if frac_str.len() > 2 || !frac_str.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let whole: i64 = whole_str.parse().ok()?;
    let cents_str = format!("{frac_str:0<2}");
    let cents: i64 = cents_str.parse().ok()?;
    whole.checked_mul(100)?.checked_add(cents)
}

fn format_minor_to_price(minor: i64) -> String {
    let whole = minor / 100;
    let cents = (minor % 100).abs();
    format!("{whole}.{cents:02}")
}

fn event_value(args: &[Value], index: usize) -> String {
    args.get(index)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// Products CRUD via shared `products_page` Host template.
#[component]
pub fn ProductsPage() -> impl IntoView {
    let tokens = use_token();
    let head = HeadCtx::expect();
    let products = RwSignal::new(Vec::<Product>::new());
    let categories = RwSignal::new(Vec::<Category>::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let notice = RwSignal::new(Option::<String>::None);
    let editing = RwSignal::new(false);
    let editing_product_id = RwSignal::new(Option::<String>::None);
    let confirm_delete_id = RwSignal::new(Option::<String>::None);
    let confirm_delete_variant_key = RwSignal::new(Option::<String>::None);

    let name_draft = RwSignal::new(String::new());
    let slug_draft = RwSignal::new(String::new());
    let description_draft = RwSignal::new(String::new());
    let category_draft = RwSignal::new(String::new());
    let enabled_draft = RwSignal::new(true);
    let variant_drafts = RwSignal::new(Vec::<VariantDraft>::new());
    let next_variant_key = RwSignal::new(1u32);
    let editing_category = RwSignal::new(false);
    let editing_category_id = RwSignal::new(Option::<String>::None);
    let confirm_delete_category_id = RwSignal::new(Option::<String>::None);
    let cat_name_draft = RwSignal::new(String::new());
    let cat_slug_draft = RwSignal::new(String::new());
    let cat_parent_draft = RwSignal::new(String::new());
    let media = RwSignal::new(Vec::<api::ProductMedia>::new());
    let media_alt_draft = RwSignal::new(String::new());

    Effect::new(move |_| {
        head.set_products();
    });

    Effect::new(move |_| {
        let _ = tokens.token.get();
        spawn_reload(tokens, products, categories, busy, error);
        if tokens.token.get().is_empty() {
            editing.set(false);
            editing_product_id.set(None);
            editing_category.set(false);
            editing_category_id.set(None);
            confirm_delete_category_id.set(None);
            notice.set(None);
        }
    });

    move || {
        products_page_view(HostCell::new(ProductsPageHost {
            products: products.get(),
            categories: categories.get(),
            busy: busy.get(),
            error: error.get(),
            notice: notice.get(),
            has_token: tokens.has_token(),
            editing: editing.get(),
            editing_product_id: editing_product_id.get(),
            confirm_delete_id: confirm_delete_id.get(),
            confirm_delete_variant_key: confirm_delete_variant_key.get(),
            name_draft: name_draft.get(),
            slug_draft: slug_draft.get(),
            description_draft: description_draft.get(),
            category_draft: category_draft.get(),
            enabled_draft: enabled_draft.get(),
            variant_drafts: variant_drafts.get(),
            editing_category: editing_category.get(),
            editing_category_id: editing_category_id.get(),
            confirm_delete_category_id: confirm_delete_category_id.get(),
            cat_name_draft: cat_name_draft.get(),
            cat_slug_draft: cat_slug_draft.get(),
            cat_parent_draft: cat_parent_draft.get(),
            media: media.get(),
            media_alt_draft: media_alt_draft.get(),
            state: PageSignals {
                tokens,
                products,
                categories,
                busy,
                error,
                notice,
                editing,
                editing_product_id,
                confirm_delete_id,
                confirm_delete_variant_key,
                name_draft,
                slug_draft,
                description_draft,
                category_draft,
                enabled_draft,
                variant_drafts,
                next_variant_key,
                editing_category,
                editing_category_id,
                confirm_delete_category_id,
                cat_name_draft,
                cat_slug_draft,
                cat_parent_draft,
                media,
                media_alt_draft,
            },
        }))
    }
}

#[derive(Clone, Copy)]
struct PageSignals {
    tokens: TokenCtx,
    products: RwSignal<Vec<Product>>,
    categories: RwSignal<Vec<Category>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    editing: RwSignal<bool>,
    editing_product_id: RwSignal<Option<String>>,
    confirm_delete_id: RwSignal<Option<String>>,
    confirm_delete_variant_key: RwSignal<Option<String>>,
    name_draft: RwSignal<String>,
    slug_draft: RwSignal<String>,
    description_draft: RwSignal<String>,
    category_draft: RwSignal<String>,
    enabled_draft: RwSignal<bool>,
    variant_drafts: RwSignal<Vec<VariantDraft>>,
    next_variant_key: RwSignal<u32>,
    editing_category: RwSignal<bool>,
    editing_category_id: RwSignal<Option<String>>,
    confirm_delete_category_id: RwSignal<Option<String>>,
    cat_name_draft: RwSignal<String>,
    cat_slug_draft: RwSignal<String>,
    cat_parent_draft: RwSignal<String>,
    media: RwSignal<Vec<api::ProductMedia>>,
    media_alt_draft: RwSignal<String>,
}

fn spawn_reload(
    tokens: TokenCtx,
    products: RwSignal<Vec<Product>>,
    categories: RwSignal<Vec<Category>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
) {
    let token = tokens.token.get();
    if token.is_empty() {
        products.set(Vec::new());
        categories.set(Vec::new());
        error.set(None);
        return;
    }
    busy.set(true);
    error.set(None);
    leptos::task::spawn_local(async move {
        match api::list_products(&token).await {
            Ok(items) => products.set(items),
            Err(msg) => {
                error.set(Some(msg));
                products.set(Vec::new());
            }
        }
        if let Ok(cats) = api::list_categories(&token).await {
            categories.set(cats);
        }
        busy.set(false);
    });
}

fn spawn_start_edit(s: &PageSignals, id: String) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    s.busy.set(true);
    s.error.set(None);
    s.notice.set(None);
    s.confirm_delete_id.set(None);
    s.confirm_delete_variant_key.set(None);
    leptos::task::spawn_local(async move {
        match api::get_product(&token, &id).await {
            Ok(detail) => {
                s.editing_product_id.set(Some(detail.id));
                s.name_draft.set(detail.name);
                s.slug_draft.set(detail.slug);
                s.description_draft
                    .set(detail.description.unwrap_or_default());
                s.category_draft.set(detail.category_id.unwrap_or_default());
                s.enabled_draft.set(detail.enabled);
                s.variant_drafts.set(
                    detail
                        .variants
                        .iter()
                        .map(VariantDraft::from_variant)
                        .collect(),
                );
                s.editing.set(true);
                if let Ok(items) = api::list_product_media(&token, &id).await {
                    s.media.set(items);
                }
            }
            Err(msg) => s.error.set(Some(msg)),
        }
        s.busy.set(false);
    });
}

fn spawn_toggle_enabled(s: &PageSignals, id: String, current_enabled: bool) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    s.busy.set(true);
    s.error.set(None);
    s.notice.set(None);
    s.confirm_delete_id.set(None);
    let body = PatchProductBody {
        enabled: Some(!current_enabled),
        ..PatchProductBody::default()
    };
    leptos::task::spawn_local(async move {
        match api::patch_product(&token, &id, &body).await {
            Ok(updated) => {
                let enabled = updated.enabled;
                let row: Product = updated.into();
                s.products.update(|rows| {
                    if let Some(slot) = rows.iter_mut().find(|item| item.id == row.id) {
                        *slot = row;
                    }
                });
                s.notice.set(Some(if enabled {
                    "Product enabled.".to_owned()
                } else {
                    "Product disabled.".to_owned()
                }));
            }
            Err(msg) => s.error.set(Some(msg)),
        }
        s.busy.set(false);
    });
}

fn spawn_delete_product(s: &PageSignals, id: String) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    s.busy.set(true);
    s.error.set(None);
    s.notice.set(None);
    s.confirm_delete_id.set(None);
    leptos::task::spawn_local(async move {
        match api::delete_product(&token, &id).await {
            Ok(()) => {
                if s.editing_product_id.get().as_deref() == Some(id.as_str()) {
                    s.editing.set(false);
                    s.editing_product_id.set(None);
                }
                s.products.update(|rows| rows.retain(|item| item.id != id));
                s.notice.set(Some("Product deleted.".to_owned()));
            }
            Err(msg) => s.error.set(Some(msg)),
        }
        s.busy.set(false);
    });
}

fn spawn_delete_variant(s: &PageSignals, product_id: String, variant_id: String, key: String) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    s.busy.set(true);
    s.error.set(None);
    s.confirm_delete_variant_key.set(None);
    leptos::task::spawn_local(async move {
        match api::delete_variant(&token, &product_id, &variant_id).await {
            Ok(()) => {
                s.variant_drafts
                    .update(|rows| rows.retain(|item| item.key != key));
                s.notice.set(Some("Variant deleted.".to_owned()));
            }
            Err(msg) => s.error.set(Some(msg)),
        }
        s.busy.set(false);
    });
}

#[allow(clippy::too_many_lines)]
fn spawn_save_product(s: &PageSignals) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    let name = s.name_draft.get().trim().to_owned();
    if name.is_empty() {
        s.error.set(Some("Product name is required.".to_owned()));
        return;
    }
    let drafts = s.variant_drafts.get();
    let editing_id = s.editing_product_id.get();
    if editing_id.is_none() && drafts.is_empty() {
        s.error.set(Some("Add at least one variant.".to_owned()));
        return;
    }

    let mut validated = Vec::with_capacity(drafts.len());
    for draft in &drafts {
        let sku = draft.sku.trim().to_owned();
        if sku.is_empty() {
            s.error
                .set(Some("Each variant must have a SKU.".to_owned()));
            return;
        }
        let Some(price_minor) = parse_price_to_minor(&draft.price_text) else {
            s.error.set(Some(format!(
                "Invalid price \"{}\". Use digits and up to 2 decimals.",
                draft.price_text
            )));
            return;
        };
        let currency = draft.currency.trim().to_ascii_uppercase();
        if currency.len() != 3 || !currency.chars().all(|ch| ch.is_ascii_alphabetic()) {
            s.error.set(Some(format!(
                "Invalid currency \"{}\". Use a 3-letter ISO code.",
                draft.currency
            )));
            return;
        }
        let Ok(stock_quantity) = draft.stock_text.trim().parse::<i32>() else {
            s.error.set(Some(format!(
                "Invalid stock quantity \"{}\".",
                draft.stock_text
            )));
            return;
        };
        if stock_quantity < 0 {
            s.error.set(Some(format!(
                "Invalid stock quantity \"{}\".",
                draft.stock_text
            )));
            return;
        }
        let label = {
            let trimmed = draft.name.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        };
        validated.push((
            draft.id.clone(),
            sku,
            label,
            price_minor,
            currency,
            stock_quantity,
        ));
    }

    let slug_trimmed = s.slug_draft.get().trim().to_owned();
    let slug = (!slug_trimmed.is_empty()).then_some(slug_trimmed);
    let description = {
        let trimmed = s.description_draft.get().trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    };
    let category_id = {
        let trimmed = s.category_draft.get().trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    };
    let enabled = s.enabled_draft.get();

    s.busy.set(true);
    s.error.set(None);
    s.notice.set(None);
    leptos::task::spawn_local(async move {
        let result = match editing_id {
            None => {
                let body = CreateProductBody {
                    name,
                    slug,
                    description,
                    category_id,
                    enabled,
                    variants: validated
                        .into_iter()
                        .map(|(_, sku, vname, price_minor, currency, stock_quantity)| {
                            CreateVariantBody {
                                sku,
                                name: vname,
                                price_minor,
                                currency,
                                stock_quantity,
                            }
                        })
                        .collect(),
                };
                api::create_product(&token, &body)
                    .await
                    .map(|_| "Product created.")
            }
            Some(product_id) => {
                let body = PatchProductBody {
                    name: Some(name),
                    slug,
                    description: Some(description),
                    category_id: Some(category_id),
                    enabled: Some(enabled),
                    variants: Some(
                        validated
                            .into_iter()
                            .map(|(id, sku, vname, price_minor, currency, stock_quantity)| {
                                UpsertVariantBody {
                                    id,
                                    sku,
                                    name: vname,
                                    price_minor,
                                    currency,
                                    stock_quantity,
                                }
                            })
                            .collect(),
                    ),
                };
                api::patch_product(&token, &product_id, &body)
                    .await
                    .map(|_| "Product updated.")
            }
        };
        match result {
            Ok(msg) => {
                s.editing.set(false);
                s.editing_product_id.set(None);
                s.notice.set(Some(msg.to_owned()));
                spawn_reload(s.tokens, s.products, s.categories, s.busy, s.error);
            }
            Err(msg) => {
                s.error.set(Some(msg));
                s.busy.set(false);
            }
        }
    });
}

fn spawn_save_category(s: &PageSignals) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    let name = s.cat_name_draft.get().trim().to_owned();
    if name.is_empty() {
        s.error.set(Some("Category name is required.".to_owned()));
        return;
    }
    let slug = s.cat_slug_draft.get().trim().to_owned();
    let parent_id = {
        let trimmed = s.cat_parent_draft.get().trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    };
    let editing_id = s.editing_category_id.get();
    leptos::task::spawn_local(async move {
        s.busy.set(true);
        s.error.set(None);
        s.notice.set(None);
        let result = if let Some(cid) = editing_id {
            let body = PatchCategoryBody {
                name: Some(name),
                slug: (!slug.is_empty()).then_some(slug),
                parent_id,
            };
            api::patch_category(&token, &cid, &body).await.map(|_| "Category updated.")
        } else {
            let body = CreateCategoryBody {
                name,
                slug: (!slug.is_empty()).then_some(slug),
                parent_id,
            };
            api::create_category(&token, &body).await.map(|_| "Category created.")
        };
        match result {
            Ok(msg) => {
                s.editing_category.set(false);
                s.editing_category_id.set(None);
                s.notice.set(Some(msg.to_owned()));
                spawn_reload(s.tokens, s.products, s.categories, s.busy, s.error);
            }
            Err(msg) => {
                s.error.set(Some(msg));
                s.busy.set(false);
            }
        }
    });
}

fn spawn_delete_category(s: &PageSignals, category_id: String) {
    let s = *s;
    let token = s.tokens.token.get();
    if token.is_empty() {
        return;
    }
    if s.confirm_delete_category_id.get().as_deref() != Some(category_id.as_str()) {
        s.confirm_delete_category_id.set(Some(category_id));
        return;
    }
    leptos::task::spawn_local(async move {
        s.busy.set(true);
        s.error.set(None);
        s.notice.set(None);
        match api::delete_category(&token, &category_id).await {
            Ok(()) => {
                s.confirm_delete_category_id.set(None);
                if s.editing_category_id.get().as_deref() == Some(category_id.as_str()) {
                    s.editing_category.set(false);
                    s.editing_category_id.set(None);
                }
                s.notice.set(Some("Category deleted.".to_owned()));
                spawn_reload(s.tokens, s.products, s.categories, s.busy, s.error);
            }
            Err(msg) => {
                s.error.set(Some(msg));
                s.busy.set(false);
            }
        }
    });
}

#[allow(clippy::struct_excessive_bools)]
struct ProductsPageHost {
    products: Vec<Product>,
    categories: Vec<Category>,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    has_token: bool,
    editing: bool,
    editing_product_id: Option<String>,
    confirm_delete_id: Option<String>,
    confirm_delete_variant_key: Option<String>,
    name_draft: String,
    slug_draft: String,
    description_draft: String,
    category_draft: String,
    enabled_draft: bool,
    variant_drafts: Vec<VariantDraft>,
    editing_category: bool,
    editing_category_id: Option<String>,
    confirm_delete_category_id: Option<String>,
    cat_name_draft: String,
    cat_slug_draft: String,
    cat_parent_draft: String,
    media: Vec<api::ProductMedia>,
    media_alt_draft: String,
    state: PageSignals,
}


enum MediaAction {
    Upload,
    SetCover(String),
    SetAlt(String, String),
    Move(String, i32),
    Delete(String),
}

#[allow(clippy::large_types_passed_by_value)]
fn spawn_media_action(s: PageSignals, action: MediaAction) {
    let token = s.tokens.token.get();
    let Some(product_id) = s.editing_product_id.get() else {
        return;
    };
    if token.is_empty() {
        return;
    }
    let file = if matches!(action, MediaAction::Upload) {
        let file = api::selected_media_file();
        if file.is_none() {
            s.error.set(Some("Choose an image file to upload.".to_owned()));
            return;
        }
        file
    } else {
        None
    };
    s.busy.set(true);
    s.error.set(None);
    leptos::task::spawn_local(async move {
        let result: Result<Option<Vec<api::ProductMedia>>, String> = match action {
            MediaAction::Upload => {
                let alt = s.media_alt_draft.get();
                match file {
                    Some(file) => api::upload_product_media(&token, &product_id, &file, &alt)
                        .await
                        .map(|()| {
                            s.media_alt_draft.set(String::new());
                            s.notice.set(Some("Image uploaded.".to_owned()));
                            None
                        }),
                    None => Ok(None),
                }
            }
            MediaAction::SetCover(id) => api::patch_product_media(
                &token,
                &product_id,
                &id,
                &serde_json::json!({ "is_cover": true }),
            )
            .await
            .map(|()| None),
            MediaAction::SetAlt(id, alt) => {
                let value = if alt.trim().is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::String(alt.trim().to_owned())
                };
                api::patch_product_media(
                    &token,
                    &product_id,
                    &id,
                    &serde_json::json!({ "alt_text": value }),
                )
                .await
                .map(|()| None)
            }
            MediaAction::Move(id, delta) => {
                let mut ids: Vec<String> = s.media.get().iter().map(|m| m.id.clone()).collect();
                let index = ids.iter().position(|item| item == &id);
                match index {
                    Some(index)
                        if (delta < 0 && index > 0)
                            || (delta > 0 && index + 1 < ids.len()) =>
                    {
                        let target = if delta < 0 { index - 1 } else { index + 1 };
                        ids.swap(index, target);
                        api::reorder_product_media(&token, &product_id, &ids)
                            .await
                            .map(Some)
                    }
                    _ => Ok(Some(s.media.get())),
                }
            }
            MediaAction::Delete(id) => api::delete_product_media(&token, &product_id, &id)
                .await
                .map(|()| {
                    s.notice.set(Some("Image deleted.".to_owned()));
                    None
                }),
        };
        match result {
            Ok(Some(items)) => s.media.set(items),
            Ok(None) => match api::list_product_media(&token, &product_id).await {
                Ok(items) => s.media.set(items),
                Err(err) => s.error.set(Some(err)),
            },
            Err(err) => s.error.set(Some(err)),
        }
        s.busy.set(false);
    });
}

impl ProductsPageHost {
    fn media_by_id(&self, id: &str) -> Option<&api::ProductMedia> {
        self.media.iter().find(|item| item.id == id)
    }
}


impl ProductsPageHost {
    fn products_map(&self) -> HashMap<&str, &Product> {
        self.products
            .iter()
            .map(|product| (product.id.as_str(), product))
            .collect()
    }

    fn category_name_by_id(&self, id: &str) -> String {
        self.categories
            .iter()
            .find(|cat| cat.id == id)
            .map_or_default(|cat| cat.name.clone())
    }

    fn update_variant(&self, key: &str, update: impl FnOnce(&mut VariantDraft)) {
        self.state.variant_drafts.update(|rows| {
            if let Some(row) = rows.iter_mut().find(|item| item.key == key) {
                update(row);
            }
        });
    }

    fn variant_field(&self, key: &str, field: fn(&VariantDraft) -> String) -> Value {
        Value::Str(
            self.variant_drafts
                .iter()
                .find(|item| item.key == key)
                .map_or_default(field),
        )
    }

    fn product_str(&self, id: &str, field: fn(&Product) -> String) -> Value {
        Value::Str(
            self.products_map()
                .get(id)
                .map_or_default(|product| field(product)),
        )
    }
}

impl Host for ProductsPageHost {
    fn get(&self, name: &str) -> Option<Value> {
        let empty = self.products.is_empty();
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "hasNotice" => Some(Value::Bool(self.notice.is_some())),
            "noticeMessage" => Some(Value::Str(self.notice.clone().unwrap_or_default())),
            "canShowActions" => Some(Value::Bool(self.has_token)),
            "loading" => Some(Value::Bool(
                self.busy && empty && self.has_token && !self.editing,
            )),
            "needsToken" => Some(Value::Bool(!self.has_token)),
            "empty" => Some(Value::Bool(
                self.has_token && !self.busy && empty && !self.editing,
            )),
            "hasProducts" => Some(Value::Bool(self.has_token && !empty)),
            "isEditing" => Some(Value::Bool(self.has_token && self.editing)),
            "isEditingExisting" => Some(Value::Bool(
                self.editing && self.editing_product_id.is_some(),
            )),
            "mediaIds" => Some(Value::List(
                self.media.iter().map(|item| Value::Str(item.id.clone())).collect(),
            )),
            "hasMedia" => Some(Value::Bool(!self.media.is_empty())),
            "emptyMedia" => Some(Value::Bool(self.media.is_empty())),
            "mediaAltDraft" => Some(Value::Str(self.media_alt_draft.clone())),
            "editorTitle" => Some(Value::Str(if self.editing_product_id.is_some() {
                "Edit product".to_owned()
            } else {
                "New product".to_owned()
            })),
            "busy" => Some(Value::Bool(self.busy)),
            "draftName" => Some(Value::Str(self.name_draft.clone())),
            "draftSlug" => Some(Value::Str(self.slug_draft.clone())),
            "draftDescription" => Some(Value::Str(self.description_draft.clone())),
            "draftCategoryId" => Some(Value::Str(self.category_draft.clone())),
            "draftEnabledValue" => Some(Value::Str(if self.enabled_draft {
                "true".to_owned()
            } else {
                "false".to_owned()
            })),
            "productIds" => Some(Value::List(
                self.products
                    .iter()
                    .map(|product| Value::Str(product.id.clone()))
                    .collect(),
            )),
            "isEditingCategory" => Some(Value::Bool(self.has_token && self.editing_category)),
            "hasCategories" => Some(Value::Bool(self.has_token && !self.categories.is_empty())),
            "emptyCategories" => Some(Value::Bool(
                self.has_token && !self.busy && self.categories.is_empty() && !self.editing_category,
            )),
            "catEditorTitle" => Some(Value::Str(if self.editing_category_id.is_some() {
                "Edit category".to_owned()
            } else {
                "New category".to_owned()
            })),
            "catSaveLabel" => Some(Value::Str(if self.editing_category_id.is_some() {
                "Save category".to_owned()
            } else {
                "Create category".to_owned()
            })),
            "catDraftName" => Some(Value::Str(self.cat_name_draft.clone())),
            "catDraftSlug" => Some(Value::Str(self.cat_slug_draft.clone())),
            "catDraftParentId" => Some(Value::Str(self.cat_parent_draft.clone())),
            "parentCategoryIds" => Some(Value::List(
                self.categories
                    .iter()
                    .filter(|cat| self.editing_category_id.as_deref() != Some(cat.id.as_str()))
                    .map(|cat| Value::Str(cat.id.clone()))
                    .collect(),
            )),
            "categoryIds" => Some(Value::List(
                self.categories
                    .iter()
                    .map(|cat| Value::Str(cat.id.clone()))
                    .collect(),
            )),
            "variantKeys" => Some(Value::List(
                self.variant_drafts
                    .iter()
                    .map(|row| Value::Str(row.key.clone()))
                    .collect(),
            )),
            _ => None,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        let id = args.first().and_then(Value::as_str).unwrap_or("");
        let media_id = id.to_owned();
        match name {
            "mediaSrc" => {
                Ok(Value::Str(
                    self.media_by_id(&media_id)
                        .map_or_else(String::new, |item| api::media_src(&item.url)),
                ))
            }
            "mediaAlt" => {
                Ok(Value::Str(
                    self.media_by_id(&media_id)
                        .and_then(|item| item.alt_text.clone())
                        .unwrap_or_default(),
                ))
            }
            "mediaIsCover" => {
                Ok(Value::Bool(
                    self.media_by_id(&media_id).is_some_and(|item| item.is_cover),
                ))
            }
            "onMediaFileChange" => Ok(Value::Unit),
            "onMediaAltInput" => {
                self.state.media_alt_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onMediaAltChange" => {
                let alt = event_value(args, 1);
                spawn_media_action(self.state, MediaAction::SetAlt(media_id, alt));
                Ok(Value::Unit)
            }
            "uploadMedia" => {
                spawn_media_action(self.state, MediaAction::Upload);
                Ok(Value::Unit)
            }
            "setMediaCover" => {
                spawn_media_action(self.state, MediaAction::SetCover(media_id));
                Ok(Value::Unit)
            }
            "moveMediaUp" => {
                spawn_media_action(self.state, MediaAction::Move(media_id, -1));
                Ok(Value::Unit)
            }
            "moveMediaDown" => {
                spawn_media_action(self.state, MediaAction::Move(media_id, 1));
                Ok(Value::Unit)
            }
            "deleteMedia" => {
                spawn_media_action(self.state, MediaAction::Delete(media_id));
                Ok(Value::Unit)
            }
            "productName" => Ok(self.product_str(id, |p| p.name.clone())),
            "productSlug" => Ok(self.product_str(id, |p| p.slug.clone())),
            "productEnabled" => Ok(self.product_str(id, |p| {
                if p.enabled {
                    "enabled".to_owned()
                } else {
                    "disabled".to_owned()
                }
            })),
            "productStatusClass" => Ok(self.product_str(id, |p| {
                if p.enabled {
                    "admin__badge admin__badge--on".to_owned()
                } else {
                    "admin__badge admin__badge--off".to_owned()
                }
            })),
            "productToggleLabel" => Ok(self.product_str(id, |p| {
                if p.enabled {
                    "Disable".to_owned()
                } else {
                    "Enable".to_owned()
                }
            })),
            "productDeleteLabel" => Ok(Value::Str(
                if self.confirm_delete_id.as_deref() == Some(id) {
                    "Confirm delete".to_owned()
                } else {
                    "Delete".to_owned()
                },
            )),
            "productCategoryName" => {
                let name = self
                    .products_map()
                    .get(id)
                    .and_then(|p| p.category_id.as_deref())
                    .map(|cid| self.category_name_by_id(cid))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "—".to_owned());
                Ok(Value::Str(name))
            }
            "categoryName" => Ok(Value::Str(self.category_name_by_id(id))),
            "categorySlug" => Ok(Value::Str(
                self.categories
                    .iter()
                    .find(|cat| cat.id == id)
                    .map_or_default(|cat| cat.slug.clone()),
            )),
            "categoryParentName" => Ok(Value::Str(
                self.categories
                    .iter()
                    .find(|cat| cat.id == id)
                    .and_then(|cat| cat.parent_id.as_deref())
                    .map_or_else(|| "Root".to_owned(), |pid| {
                        let name = self.category_name_by_id(pid);
                        if name.is_empty() { "—".to_owned() } else { name }
                    }),
            )),
            "categoryDeleteLabel" => Ok(Value::Str(
                if self.confirm_delete_category_id.as_deref() == Some(id) {
                    "Confirm delete".to_owned()
                } else {
                    "Delete".to_owned()
                },
            )),
            "startCreateCategory" => {
                self.state.error.set(None);
                self.state.notice.set(None);
                self.state.confirm_delete_category_id.set(None);
                self.state.editing_category_id.set(None);
                self.state.cat_name_draft.set(String::new());
                self.state.cat_slug_draft.set(String::new());
                self.state.cat_parent_draft.set(String::new());
                self.state.editing_category.set(true);
                Ok(Value::Unit)
            }
            "startEditCategory" => {
                if let Some(cat) = self.categories.iter().find(|item| item.id == id) {
                    self.state.error.set(None);
                    self.state.notice.set(None);
                    self.state.confirm_delete_category_id.set(None);
                    self.state.editing_category_id.set(Some(cat.id.clone()));
                    self.state.cat_name_draft.set(cat.name.clone());
                    self.state.cat_slug_draft.set(cat.slug.clone());
                    self.state
                        .cat_parent_draft
                        .set(cat.parent_id.clone().unwrap_or_default());
                    self.state.editing_category.set(true);
                }
                Ok(Value::Unit)
            }
            "cancelCategoryEdit" => {
                self.state.editing_category.set(false);
                self.state.editing_category_id.set(None);
                Ok(Value::Unit)
            }
            "onCatNameInput" => {
                self.state.cat_name_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onCatSlugInput" => {
                self.state.cat_slug_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onCatParentChange" => {
                self.state.cat_parent_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "saveCategory" => {
                spawn_save_category(&self.state);
                Ok(Value::Unit)
            }
            "deleteCategory" => {
                spawn_delete_category(&self.state, id.to_owned());
                Ok(Value::Unit)
            }
            "variantSku" => Ok(self.variant_field(id, |v| v.sku.clone())),
            "variantName" => Ok(self.variant_field(id, |v| v.name.clone())),
            "variantPrice" => Ok(self.variant_field(id, |v| v.price_text.clone())),
            "variantCurrency" => Ok(self.variant_field(id, |v| v.currency.clone())),
            "variantStock" => Ok(self.variant_field(id, |v| v.stock_text.clone())),
            "variantRemoveLabel" => {
                let has_id = self
                    .variant_drafts
                    .iter()
                    .any(|row| row.key == id && row.id.is_some());
                let label = if has_id && self.confirm_delete_variant_key.as_deref() == Some(id) {
                    "Confirm"
                } else {
                    "Remove"
                };
                Ok(Value::Str(label.to_owned()))
            }
            "onNameInput" => {
                self.state.name_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onSlugInput" => {
                self.state.slug_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onDescriptionInput" => {
                self.state.description_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onCategoryChange" => {
                self.state.category_draft.set(event_value(args, 0));
                Ok(Value::Unit)
            }
            "onEnabledChange" => {
                self.state.enabled_draft.set(event_value(args, 0) == "true");
                Ok(Value::Unit)
            }
            "onVariantSkuInput" => {
                let val = event_value(args, 1);
                self.update_variant(id, |row| row.sku = val);
                Ok(Value::Unit)
            }
            "onVariantNameInput" => {
                let val = event_value(args, 1);
                self.update_variant(id, |row| row.name = val);
                Ok(Value::Unit)
            }
            "onVariantPriceInput" => {
                let val = event_value(args, 1);
                self.update_variant(id, |row| row.price_text = val);
                Ok(Value::Unit)
            }
            "onVariantCurrencyInput" => {
                let val = event_value(args, 1).to_ascii_uppercase();
                self.update_variant(id, |row| row.currency = val);
                Ok(Value::Unit)
            }
            "onVariantStockInput" => {
                let val = event_value(args, 1);
                self.update_variant(id, |row| row.stock_text = val);
                Ok(Value::Unit)
            }
            "startCreate" => {
                let key_num = self.state.next_variant_key.get();
                self.state.next_variant_key.set(key_num + 1);
                self.state.error.set(None);
                self.state.notice.set(None);
                self.state.confirm_delete_id.set(None);
                self.state.confirm_delete_variant_key.set(None);
                self.state.editing_product_id.set(None);
                self.state.name_draft.set(String::new());
                self.state.slug_draft.set(String::new());
                self.state.description_draft.set(String::new());
                self.state.category_draft.set(String::new());
                self.state.enabled_draft.set(true);
                self.state
                    .variant_drafts
                    .set(vec![VariantDraft::blank(format!("new-{key_num}"))]);
                self.state.editing.set(true);
                Ok(Value::Unit)
            }
            "startEdit" => {
                spawn_start_edit(&self.state, id.to_owned());
                Ok(Value::Unit)
            }
            "cancelEdit" => {
                self.state.editing.set(false);
                self.state.editing_product_id.set(None);
                self.state.confirm_delete_variant_key.set(None);
                self.state.error.set(None);
                Ok(Value::Unit)
            }
            "addVariantRow" => {
                let key_num = self.state.next_variant_key.get();
                self.state.next_variant_key.set(key_num + 1);
                self.state
                    .variant_drafts
                    .update(|rows| rows.push(VariantDraft::blank(format!("new-{key_num}"))));
                Ok(Value::Unit)
            }
            "removeVariantRow" => {
                let row = self.variant_drafts.iter().find(|item| item.key == id);
                let Some(row) = row else {
                    return Ok(Value::Unit)
                };
                match row.id.clone() {
                    None => {
                        let key = id.to_owned();
                        self.state
                            .variant_drafts
                            .update(|rows| rows.retain(|item| item.key != key));
                    }
                    Some(variant_id) => {
                        if self.confirm_delete_variant_key.as_deref() != Some(id) {
                            self.state
                                .confirm_delete_variant_key
                                .set(Some(id.to_owned()));
                        } else if let Some(product_id) = self.editing_product_id.clone() {
                            spawn_delete_variant(
                                &self.state,
                                product_id,
                                variant_id,
                                id.to_owned(),
                            );
                        }
                    }
                }
                Ok(Value::Unit)
            }
            "saveProduct" => {
                spawn_save_product(&self.state);
                Ok(Value::Unit)
            }
            "toggleEnabled" => {
                if let Some(product) = self.products_map().get(id) {
                    spawn_toggle_enabled(&self.state, id.to_owned(), product.enabled);
                }
                Ok(Value::Unit)
            }
            "deleteProduct" => {
                if self.confirm_delete_id.as_deref() == Some(id) {
                    spawn_delete_product(&self.state, id.to_owned());
                } else {
                    self.state.confirm_delete_id.set(Some(id.to_owned()));
                }
                Ok(Value::Unit)
            }
            "reload" => {
                self.state.confirm_delete_id.set(None);
                spawn_reload(
                    self.state.tokens,
                    self.state.products,
                    self.state.categories,
                    self.state.busy,
                    self.state.error,
                );
                Ok(Value::Unit)
            }
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimal_prices_to_minor_units() {
        assert_eq!(parse_price_to_minor("19.90"), Some(1990));
        assert_eq!(parse_price_to_minor("19,5"), Some(1950));
        assert_eq!(parse_price_to_minor("45"), Some(4500));
        assert_eq!(parse_price_to_minor("0"), Some(0));
        assert_eq!(parse_price_to_minor("12.345"), None);
        assert_eq!(parse_price_to_minor("-1"), None);
        assert_eq!(parse_price_to_minor("abc"), None);
    }

    #[test]
    fn formats_minor_units_to_decimal() {
        assert_eq!(format_minor_to_price(1990), "19.90");
        assert_eq!(format_minor_to_price(5), "0.05");
        assert_eq!(format_minor_to_price(0), "0.00");
    }
}
