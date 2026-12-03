//! Front-office Serenade delivery mode (`RUSTASHOP_SHOP_MODE`).

/// Environment variable selecting Serenade shop delivery.
pub const SHOP_MODE_ENV: &str = "RUSTASHOP_SHOP_MODE";

/// Serenade shop SEO delivery (Angular shop is separate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopMode {
    /// Build-time HTML into Trunk `dist/` (`make shop-ssg`).
    Ssg,
    /// Request-time HTML from `rustashop-api` + Trunk assets + wasm hydrate.
    Universal,
}

impl ShopMode {
    /// Parses `ssg` or `universal` (case-insensitive).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ssg" => Some(Self::Ssg),
            "universal" => Some(Self::Universal),
            _ => None,
        }
    }
}

/// Reads [`SHOP_MODE_ENV`]. `None` means API-only (no FO HTML from this process).
#[must_use]
pub fn shop_mode_from_env() -> Option<ShopMode> {
    std::env::var(SHOP_MODE_ENV)
        .ok()
        .as_deref()
        .and_then(ShopMode::parse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modes() {
        assert_eq!(ShopMode::parse("ssg"), Some(ShopMode::Ssg));
        assert_eq!(ShopMode::parse("UNIVERSAL"), Some(ShopMode::Universal));
        assert_eq!(ShopMode::parse("spa"), None);
    }
}
