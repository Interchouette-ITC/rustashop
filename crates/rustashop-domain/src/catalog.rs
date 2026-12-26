//! Catalog aggregates, write inputs, and validation helpers.

use serde::{Deserialize, Serialize};

use crate::{Currency, DomainError, Money, product_slug};

/// Category tree node.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    /// Stable identifier.
    pub id: String,
    /// Optional parent category id.
    pub parent_id: Option<String>,
    /// URL slug unique within the parent.
    pub slug: String,
    /// Display name.
    pub name: String,
}

/// Sellable product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Product {
    /// Stable identifier.
    pub id: String,
    /// Optional category id.
    pub category_id: Option<String>,
    /// Unique URL slug.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Optional long description.
    pub description: Option<String>,
    /// Whether the product is offered for sale.
    pub enabled: bool,
}

/// Purchasable SKU with integer minor-unit price.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductVariant {
    /// Stable identifier.
    pub id: String,
    /// Parent product id.
    pub product_id: String,
    /// Unique stock-keeping unit.
    pub sku: String,
    /// Optional variant label.
    pub name: Option<String>,
    /// Unit price in minor units.
    pub price: Money,
    /// Available stock quantity.
    pub stock_quantity: i32,
}

/// Validated input for creating a purchasable variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProductVariant {
    /// Unique stock-keeping unit (trimmed, non-empty).
    pub sku: String,
    /// Optional variant label (trimmed; empty collapsed to `None`).
    pub name: Option<String>,
    /// Non-negative unit price in minor units.
    pub price: Money,
    /// Non-negative stock quantity.
    pub stock_quantity: i32,
}

impl NewProductVariant {
    /// Validates and normalizes a new variant input.
    ///
    /// # Errors
    ///
    /// Returns a [`DomainError`] if the SKU is empty, currency is invalid,
    /// price is negative, or stock is negative.
    ///
    /// # Examples
    ///
    /// ```
    /// use rustashop_domain::NewProductVariant;
    ///
    /// let variant = NewProductVariant::try_new(" TEE-M ", Some(" Medium "), 1999, "eur", 5).unwrap();
    /// assert_eq!(variant.sku, "TEE-M");
    /// assert_eq!(variant.price.currency.as_str(), "EUR");
    /// assert_eq!(variant.stock_quantity, 5);
    /// ```
    pub fn try_new(
        sku: &str,
        name: Option<&str>,
        price_minor: i64,
        currency: &str,
        stock_quantity: i32,
    ) -> Result<Self, DomainError> {
        let sku = validate_sku(sku)?;
        let name = normalize_optional_text(name);
        let price = validate_price(price_minor, currency)?;
        validate_stock(stock_quantity)?;
        Ok(Self {
            sku,
            name,
            price,
            stock_quantity,
        })
    }
}

/// Validated input for creating a product with at least one variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProduct {
    /// Optional category id.
    pub category_id: Option<String>,
    /// Normalized unique URL slug.
    pub slug: String,
    /// Trimmed non-empty display name.
    pub name: String,
    /// Optional long description (trimmed; empty collapsed to `None`).
    pub description: Option<String>,
    /// Whether the product is offered for sale.
    pub enabled: bool,
    /// Initial variants (always non-empty).
    pub variants: Vec<NewProductVariant>,
}

impl NewProduct {
    /// Validates and normalizes a new product with its initial variants.
    ///
    /// When `raw_slug` is `None` or blank, the slug is derived from `name`.
    ///
    /// # Errors
    ///
    /// Returns a [`DomainError`] when the name is empty, the slug normalizes
    /// to empty, or no variants are provided.
    ///
    /// # Examples
    ///
    /// ```
    /// use rustashop_domain::{NewProduct, NewProductVariant};
    ///
    /// let variant = NewProductVariant::try_new("MUG-1", None, 1200, "EUR", 10).unwrap();
    /// let product = NewProduct::try_new(None, None, "Ceramic Mug", Some(" Handmade "), true, vec![variant]).unwrap();
    /// assert_eq!(product.slug, "ceramic-mug");
    /// assert_eq!(product.description.as_deref(), Some("Handmade"));
    /// ```
    pub fn try_new(
        category_id: Option<&str>,
        raw_slug: Option<&str>,
        name: &str,
        description: Option<&str>,
        enabled: bool,
        variants: Vec<NewProductVariant>,
    ) -> Result<Self, DomainError> {
        let name = validate_product_name(name)?;
        let slug_source = raw_slug
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(name.as_str());
        let slug = product_slug(slug_source)?;
        if variants.is_empty() {
            return Err(DomainError::MissingVariants);
        }
        Ok(Self {
            category_id: normalize_optional_text(category_id),
            slug,
            name,
            description: normalize_optional_text(description),
            enabled,
            variants,
        })
    }
}

/// Partial update for an existing variant.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateProductVariant {
    /// New SKU when present.
    pub sku: Option<String>,
    /// `None` leaves unchanged; `Some(None)` clears; `Some(Some(v))` sets.
    pub name: Option<Option<String>>,
    /// New unit price in minor units when present.
    pub price_minor: Option<i64>,
    /// New ISO currency code when present.
    pub currency: Option<Currency>,
    /// New stock quantity when present.
    pub stock_quantity: Option<i32>,
}

/// Variant upsert entry inside a product update payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpsertProductVariant {
    /// Update an existing variant on the product.
    Update {
        /// Existing variant id.
        id: String,
        /// Fields to change.
        patch: UpdateProductVariant,
    },
    /// Create a new variant attached to the product.
    Create(NewProductVariant),
}

/// Partial update for an existing product.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateProduct {
    /// `None` leaves unchanged; `Some(None)` clears; `Some(Some(id))` sets.
    pub category_id: Option<Option<String>>,
    /// Normalized slug when present.
    pub slug: Option<String>,
    /// Trimmed non-empty name when present.
    pub name: Option<String>,
    /// `None` leaves unchanged; `Some(None)` clears; `Some(Some(text))` sets.
    pub description: Option<Option<String>>,
    /// Storefront visibility flag when present.
    pub enabled: Option<bool>,
    /// Optional variant creates/updates (omitted variants are kept).
    pub variants: Option<Vec<UpsertProductVariant>>,
}

/// Trims and validates a product display name.
///
/// # Errors
///
/// Returns [`DomainError::InvalidProductName`] if the trimmed name is empty.
pub fn validate_product_name(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::InvalidProductName);
    }
    Ok(trimmed.to_owned())
}

/// Trims and validates a variant SKU.
///
/// # Errors
///
/// Returns [`DomainError::InvalidSku`] if the trimmed SKU is empty.
pub fn validate_sku(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::InvalidSku);
    }
    Ok(trimmed.to_owned())
}

/// Validates a non-negative unit price and ISO currency code.
///
/// # Errors
///
/// Returns [`DomainError::NegativePrice`] or [`DomainError::InvalidCurrency`].
pub fn validate_price(price_minor: i64, currency: &str) -> Result<Money, DomainError> {
    if price_minor < 0 {
        return Err(DomainError::NegativePrice(price_minor));
    }
    let currency = Currency::new(currency)?;
    Ok(Money::new(price_minor, currency))
}

/// Validates a non-negative stock quantity.
///
/// # Errors
///
/// Returns [`DomainError::NegativeStock`] when `stock_quantity < 0`.
pub const fn validate_stock(stock_quantity: i32) -> Result<i32, DomainError> {
    if stock_quantity < 0 {
        return Err(DomainError::NegativeStock(stock_quantity));
    }
    Ok(stock_quantity)
}

/// Trims optional text and collapses empty strings to `None`.
#[must_use]
pub fn normalize_optional_text(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_variant_serde_roundtrip() {
        let variant = ProductVariant {
            id: "v1".to_owned(),
            product_id: "p1".to_owned(),
            sku: "HOODIE-M".to_owned(),
            name: Some("Medium".to_owned()),
            price: Money::new(4500, Currency::new("EUR").unwrap()),
            stock_quantity: 3,
        };
        let json = serde_json::to_string(&variant).unwrap();
        let parsed: ProductVariant = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, variant);
    }

    #[test]
    fn category_and_product_serde_roundtrip() {
        let category = Category {
            id: "c1".to_owned(),
            parent_id: None,
            slug: "hoodies".to_owned(),
            name: "Hoodies".to_owned(),
        };
        let product = Product {
            id: "p1".to_owned(),
            category_id: Some(category.id.clone()),
            slug: "classic-hoodie".to_owned(),
            name: "Classic Hoodie".to_owned(),
            description: Some("Warm".to_owned()),
            enabled: true,
        };
        let category_json = serde_json::to_string(&category).unwrap();
        let product_json = serde_json::to_string(&product).unwrap();
        assert_eq!(
            serde_json::from_str::<Category>(&category_json).unwrap(),
            category
        );
        assert_eq!(
            serde_json::from_str::<Product>(&product_json).unwrap(),
            product
        );
    }

    #[test]
    fn validates_new_product_and_variants() {
        let variant =
            NewProductVariant::try_new(" HOODIE-L ", Some(" Large "), 4500, "eur", 4).unwrap();
        assert_eq!(variant.sku, "HOODIE-L");
        assert_eq!(variant.name.as_deref(), Some("Large"));
        assert_eq!(variant.price.currency.as_str(), "EUR");

        let product = NewProduct::try_new(
            Some("  cat-1 "),
            None,
            " Classic Hoodie ",
            Some("   "),
            true,
            vec![variant],
        )
        .unwrap();
        assert_eq!(product.category_id.as_deref(), Some("cat-1"));
        assert_eq!(product.slug, "classic-hoodie");
        assert_eq!(product.name, "Classic Hoodie");
        assert_eq!(product.description, None);

        assert_eq!(
            NewProduct::try_new(None, None, " ", None, true, vec![]),
            Err(DomainError::InvalidProductName)
        );
        assert_eq!(
            NewProduct::try_new(None, None, "Ok", None, true, vec![]),
            Err(DomainError::MissingVariants)
        );
        assert_eq!(
            NewProductVariant::try_new(" ", None, 100, "EUR", 0),
            Err(DomainError::InvalidSku)
        );
        assert_eq!(
            NewProductVariant::try_new("SKU", None, -1, "EUR", 0),
            Err(DomainError::NegativePrice(-1))
        );
        assert_eq!(
            NewProductVariant::try_new("SKU", None, 100, "EUR", -2),
            Err(DomainError::NegativeStock(-2))
        );
        assert!(matches!(
            NewProductVariant::try_new("SKU", None, 100, "ZZ", 0),
            Err(DomainError::InvalidCurrency(_))
        ));
    }

    #[test]
    fn explicit_slug_overrides_name() {
        let variant = NewProductVariant::try_new("SKU-1", None, 0, "USD", 0).unwrap();
        let product = NewProduct::try_new(
            None,
            Some("Custom Slug!"),
            "My Name",
            None,
            false,
            vec![variant],
        )
        .unwrap();
        assert_eq!(product.slug, "custom-slug");
        assert!(!product.enabled);
    }
}
