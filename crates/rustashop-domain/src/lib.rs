//! Commerce domain types. Persistence adapters live outside this crate.
//!
//! Money uses integer minor units and an ISO currency code, matching Sylius order
//! totals (`getTotal(): int`) rather than float cart math.

mod ai_tools;
mod cart;
mod catalog;
mod error;
mod media;
mod money;
mod order;
mod order_workflow;
mod product_slug;
mod repositories;

pub use ai_tools::{
    TOOLS, ToolDescriptor, ToolEffect, ToolExposure, ToolScope, tool_by_name, tools_catalog_json,
    tools_for_remote_mcp, tools_for_webmcp,
};
pub use cart::{Cart, CartLine, CartStatus};
pub use catalog::{
    Category, CategoryTreeNode, NewCategory, NewProduct, NewProductVariant, Product,
    ProductVariant, UpdateCategory, UpdateProduct, UpdateProductVariant, UpsertProductVariant,
    build_category_tree, category_slug, normalize_optional_text, validate_category_name,
    validate_price, validate_product_name, validate_sku, validate_stock,
};
pub use error::DomainError;
pub use media::{
    MEDIA_ALT_MAX_CHARS, MEDIA_MAX_BYTES, MEDIA_MIME_TYPES, NewProductMedia, ProductMedia,
    UpdateProductMedia, cover_media, detect_image_mime, media_extension, validate_alt_text,
};
pub use money::{Currency, Money};
pub use order::{Order, OrderLine, OrderState, PAYMENT_STATUS_PENDING};
pub use order_workflow::{assert_order_transition, order_definition};
pub use product_slug::product_slug;
pub use repositories::{CartRepository, CategoryRepository, ProductRepository};
