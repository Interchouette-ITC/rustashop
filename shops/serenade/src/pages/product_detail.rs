use std::collections::HashMap;

use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use rangular::aot::HostCell;
use rangular::host::{Host, HostError, Value};

use crate::api::{self, ProductDetail, ProductVariant};
use crate::cart::use_cart;
use crate::head::HeadCtx;
use crate::visual::{product_monogram, product_visual_class};

include!(concat!(env!("OUT_DIR"), "/rangular/product_detail_view.rs"));

/// Product detail + add-to-cart (shared `product_detail` template).
#[component]
pub fn ProductDetailPage() -> impl IntoView {
    let params = use_params_map();
    let cart = use_cart();
    let head = HeadCtx::expect();
    let product = RwSignal::new(None::<ProductDetail>);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(None::<String>);
    let notice = RwSignal::new(None::<String>);
    let selected_variant = RwSignal::new(String::new());
    let quantity = RwSignal::new(1_i32);
    let selected_image = RwSignal::new(String::new());
    let adding = RwSignal::new(false);

    Effect::new(move |_| {
        let id = params.read().get("id").unwrap_or_default();
        if id.is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            loading.set(true);
            error.set(None);
            notice.set(None);
            match api::get_product(&id).await {
                Ok(detail) => {
                    if !detail.is_listed() {
                        // Still show detail for direct links / debugging.
                    }
                    head.set_product(&detail.name, &detail.id, detail.description.as_deref());
                    selected_variant.set(first_variant_id(&detail));
                    product.set(Some(detail));
                }
                Err(err) => {
                    product.set(None);
                    error.set(Some(err));
                }
            }
            loading.set(false);
        });
    });

    move || {
        let add_line = {
            let cart = cart;
            let selected_variant = selected_variant;
            let quantity = quantity;
            let notice = notice;
            let error = error;
            let adding = adding;
            move || {
                let variant_id = selected_variant.get();
                let qty = quantity.get().max(1);
                if variant_id.is_empty() {
                    return;
                }
                adding.set(true);
                leptos::task::spawn_local(async move {
                    match cart.add_line(&variant_id, qty).await {
                        Ok(_) => notice.set(Some("Added to cart.".into())),
                        Err(err) => error.set(Some(err)),
                    }
                    adding.set(false);
                });
            }
        };
        product_detail_view(HostCell::new(ProductDetailHost {
            product: product.get(),
            loading: loading.get(),
            error: error.get(),
            notice: notice.get(),
            selected_variant,
            quantity,
            adding,
            selected_image,
            cart_busy: cart.busy.get(),
            add_line: Box::new(add_line),
        }))
    }
}

fn first_variant_id(detail: &ProductDetail) -> String {
    detail
        .variants
        .first()
        .map_or_default(|variant| variant.id.clone())
}

struct ProductDetailHost {
    product: Option<ProductDetail>,
    loading: bool,
    error: Option<String>,
    notice: Option<String>,
    selected_variant: RwSignal<String>,
    quantity: RwSignal<i32>,
    adding: RwSignal<bool>,
    selected_image: RwSignal<String>,
    cart_busy: bool,
    add_line: Box<dyn Fn()>,
}

impl ProductDetailHost {
    fn variants(&self) -> &[ProductVariant] {
        self.product
            .as_ref()
            .map_or(&[], |product| product.variants.as_slice())
    }

    fn images(&self) -> &[crate::api::ProductImage] {
        self.product
            .as_ref()
            .map_or(&[], |product| product.images.as_slice())
    }

    fn current_image(&self) -> Option<&crate::api::ProductImage> {
        let images = self.images();
        let selected = self.selected_image.get();
        images
            .iter()
            .find(|image| image.id == selected)
            .or_else(|| crate::api::cover_image(images))
    }

    fn image_alt(&self, image: Option<&crate::api::ProductImage>) -> String {
        image
            .and_then(|image| image.alt_text.clone())
            .filter(|alt| !alt.is_empty())
            .unwrap_or_else(|| {
                self.product
                    .as_ref()
                    .map_or_default(|product| product.name.clone())
            })
    }

    fn variant_map(&self) -> HashMap<&str, &ProductVariant> {
        self.variants()
            .iter()
            .map(|variant| (variant.id.as_str(), variant))
            .collect()
    }
}

impl Host for ProductDetailHost {
    fn get(&self, name: &str) -> Option<Value> {
        let product = self.product.as_ref();
        match name {
            "hasError" => Some(Value::Bool(self.error.is_some())),
            "errorMessage" => Some(Value::Str(self.error.clone().unwrap_or_default())),
            "loading" => Some(Value::Bool(self.loading)),
            "hasProduct" => Some(Value::Bool(product.is_some())),
            "productName" => Some(Value::Str(product.map_or_default(|p| p.name.clone()))),
            "productSlug" => Some(Value::Str(product.map_or_default(|p| p.slug.clone()))),
            "hasImages" => Some(Value::Bool(!self.images().is_empty())),
            "hasMultipleImages" => Some(Value::Bool(self.images().len() > 1)),
            "imageIds" => Some(Value::List(
                self.images()
                    .iter()
                    .map(|image| Value::Str(image.id.clone()))
                    .collect(),
            )),
            "selectedImageSrc" => Some(Value::Str(
                self.current_image()
                    .map_or_else(String::new, |image| crate::api::media_url(&image.url)),
            )),
            "selectedImageAlt" => Some(Value::Str(self.image_alt(self.current_image()))),
            "productMonogram" => Some(Value::Str(
                product.map_or_default(|p| product_monogram(&p.name)),
            )),
            "productVisualClass" => Some(Value::Str(product.map_or_else(
                || product_visual_class("rustashop"),
                |p| product_visual_class(if p.slug.is_empty() { &p.name } else { &p.slug }),
            ))),
            "selectedPrice" => Some(Value::Str(
                self.variant_map()
                    .get(self.selected_variant.get().as_str())
                    .map_or_default(|v| v.price.display()),
            )),
            "selectedStockLabel" => Some(Value::Str(
                self.variant_map()
                    .get(self.selected_variant.get().as_str())
                    .map_or_default(|v| {
                        if v.stock_quantity <= 0 {
                            "Out of stock".to_owned()
                        } else if v.stock_quantity <= 5 {
                            format!("Low stock · {} left", v.stock_quantity)
                        } else {
                            format!("In stock · {} available", v.stock_quantity)
                        }
                    }),
            )),
            "selectedStockBadgeClass" => Some(Value::Str(
                self.variant_map()
                    .get(self.selected_variant.get().as_str())
                    .map_or_else(
                        || "rs-badge rs-badge--danger".to_owned(),
                        |v| {
                            if v.stock_quantity <= 0 {
                                "rs-badge rs-badge--danger".to_owned()
                            } else if v.stock_quantity <= 5 {
                                "rs-badge rs-badge--warn".to_owned()
                            } else {
                                "rs-badge rs-badge--success".to_owned()
                            }
                        },
                    ),
            )),
            "productDescription" => Some(Value::Str(
                product
                    .and_then(|p| p.description.clone())
                    .unwrap_or_default(),
            )),
            "notice" => Some(Value::Str(self.notice.clone().unwrap_or_default())),
            "emptyVariants" => Some(Value::Bool(product.is_some() && self.variants().is_empty())),
            "hasVariants" => Some(Value::Bool(!self.variants().is_empty())),
            "variantIds" => Some(Value::List(
                self.variants()
                    .iter()
                    .map(|variant| Value::Str(variant.id.clone()))
                    .collect(),
            )),
            "selectedVariantId" => Some(Value::Str(self.selected_variant.get())),
            "quantity" => Some(Value::Str(self.quantity.get().to_string())),
            "adding" => Some(Value::Bool(self.adding.get())),
            "addDisabled" => Some(Value::Bool(
                self.adding.get() || self.cart_busy || self.selected_variant.get().is_empty(),
            )),
            "addLabel" => Some(Value::Str(if self.adding.get() {
                "Adding...".to_owned()
            } else {
                "Add to cart".to_owned()
            })),
            "catalogHref" => Some(Value::Str("/".to_owned())),
            "cartHref" => Some(Value::Str("/cart".to_owned())),
            _ => None,
        }
    }

    fn set(&mut self, name: &str, value: Value) -> Result<(), HostError> {
        match name {
            "selectedVariantId" => {
                self.selected_variant
                    .set(value.as_str().unwrap_or("").to_owned());
                Ok(())
            }
            "quantity" => {
                let raw = value.as_str().unwrap_or("1");
                self.quantity.set(raw.parse::<i32>().unwrap_or(1).max(1));
                Ok(())
            }
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }

    fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        match name {
            "imageSrc" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(Value::Str(
                    self.images()
                        .iter()
                        .find(|image| image.id == id)
                        .map_or_else(String::new, |image| crate::api::media_url(&image.url)),
                ))
            }
            "imageAlt" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                let image = self.images().iter().find(|image| image.id == id);
                Ok(Value::Str(self.image_alt(image)))
            }
            "imageSelected" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                Ok(Value::Bool(
                    self.current_image().is_some_and(|image| image.id == id),
                ))
            }
            "imageThumbClass" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                let active = self.current_image().is_some_and(|image| image.id == id);
                Ok(Value::Str(if active {
                    "detail__thumb detail__thumb--active".to_owned()
                } else {
                    "detail__thumb".to_owned()
                }))
            }
            "selectImage" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                self.selected_image.set(id.to_owned());
                Ok(Value::Unit)
            }
            "variantLabel" => {
                let id = args.first().and_then(Value::as_str).unwrap_or("");
                let label = self
                    .variant_map()
                    .get(id)
                    .map_or_else(String::new, |variant| {
                        let _parent = variant.parent_product_id();
                        let title = variant.name.clone().unwrap_or_else(|| variant.sku.clone());
                        format!(
                            "{title} - {} (stock {})",
                            variant.price.display(),
                            variant.stock_quantity
                        )
                    });
                Ok(Value::Str(label))
            }
            "setVariant" => {
                let id = args
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                self.selected_variant.set(id);
                Ok(Value::Unit)
            }
            "setQuantity" => {
                let raw = args.first().and_then(Value::as_str).unwrap_or("1");
                self.quantity.set(raw.parse::<i32>().unwrap_or(1).max(1));
                Ok(Value::Unit)
            }
            "incrementQuantity" => {
                self.quantity.set(self.quantity.get().max(1) + 1);
                Ok(Value::Unit)
            }
            "decrementQuantity" => {
                self.quantity.set((self.quantity.get() - 1).max(1));
                Ok(Value::Unit)
            }
            "addToCart" => {
                (self.add_line)();
                Ok(Value::Unit)
            }
            _ => Err(HostError::UnknownMember(name.to_owned())),
        }
    }
}
