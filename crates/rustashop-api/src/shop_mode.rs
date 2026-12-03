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
    use std::sync::Mutex;

    use super::*;

    static SHOP_MODE_ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn parses_modes() {
        assert_eq!(ShopMode::parse("ssg"), Some(ShopMode::Ssg));
        assert_eq!(ShopMode::parse("UNIVERSAL"), Some(ShopMode::Universal));
        assert_eq!(ShopMode::parse("  ssg  "), Some(ShopMode::Ssg));
        assert_eq!(ShopMode::parse("spa"), None);
    }

    #[test]
    fn shop_mode_from_env_reads_var() {
        let _guard = SHOP_MODE_ENV_LOCK.lock().expect("shop mode env lock");
        // SAFETY: exclusive lock for this process env key during the test.
        unsafe {
            std::env::remove_var(SHOP_MODE_ENV);
        }
        assert_eq!(shop_mode_from_env(), None);

        unsafe {
            std::env::set_var(SHOP_MODE_ENV, "ssg");
        }
        assert_eq!(shop_mode_from_env(), Some(ShopMode::Ssg));

        unsafe {
            std::env::set_var(SHOP_MODE_ENV, "universal");
        }
        assert_eq!(shop_mode_from_env(), Some(ShopMode::Universal));

        unsafe {
            std::env::set_var(SHOP_MODE_ENV, "spa");
        }
        assert_eq!(shop_mode_from_env(), None);

        unsafe {
            std::env::remove_var(SHOP_MODE_ENV);
        }
    }
}
