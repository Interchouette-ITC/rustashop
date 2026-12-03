//! HTTP envelope auth and request-scoped bearer forwarding for MCP.

use std::sync::Mutex;

/// Env: require `Authorization` on Streamable HTTP (any non-empty bearer).
pub const REQUIRE_AUTH_ENV: &str = "RUSTASHOP_MCP_REQUIRE_AUTH";

/// Env: expected HTTP bearer; when set, implies require-auth and exact match.
pub const HTTP_TOKEN_ENV: &str = "RUSTASHOP_MCP_HTTP_TOKEN";

/// Env: `shop` | `admin` | `all` (default `all`).
pub const AUDIENCE_ENV: &str = "RUSTASHOP_MCP_AUDIENCE";

/// MCP audience filter for the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpAudience {
    /// Shop-scoped tools only.
    Shop,
    /// Admin-scoped tools only.
    Admin,
    /// Full catalog.
    All,
}

impl McpAudience {
    /// Parses audience from environment (`shop` / `admin` / `all`).
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var(AUDIENCE_ENV).as_deref() {
            Ok("shop" | "SHOP") => Self::Shop,
            Ok("admin" | "ADMIN") => Self::Admin,
            _ => Self::All,
        }
    }
}

/// HTTP envelope auth settings.
#[derive(Debug, Clone)]
pub struct HttpAuthConfig {
    /// When true, requests without Authorization are rejected.
    pub require_auth: bool,
    /// When set, bearer must equal this value.
    pub http_token: Option<String>,
}

impl HttpAuthConfig {
    /// Loads from `RUSTASHOP_MCP_REQUIRE_AUTH` / `RUSTASHOP_MCP_HTTP_TOKEN`.
    #[must_use]
    pub fn from_env() -> Self {
        let http_token = std::env::var(HTTP_TOKEN_ENV).ok().filter(|s| !s.is_empty());
        let require_auth = http_token.is_some()
            || matches!(
                std::env::var(REQUIRE_AUTH_ENV).as_deref(),
                Ok("1" | "true" | "TRUE" | "yes" | "YES")
            );
        Self {
            require_auth,
            http_token,
        }
    }

    /// Open envelope (tests / local stdio-equivalent HTTP).
    #[must_use]
    pub const fn open() -> Self {
        Self {
            require_auth: false,
            http_token: None,
        }
    }

    /// Validates `Authorization` header value (`Bearer …` or raw token).
    ///
    /// # Errors
    ///
    /// Returns a short reason when the envelope must reject the request.
    pub fn check_authorization(&self, authorization: Option<&str>) -> Result<(), &'static str> {
        if !self.require_auth {
            return Ok(());
        }
        let Some(token) = bearer_token(authorization) else {
            return Err("missing Authorization");
        };
        if token.is_empty() {
            return Err("empty bearer");
        }
        if let Some(expected) = &self.http_token
            && token != expected
        {
            return Err("invalid bearer");
        }
        Ok(())
    }
}

/// Extracts a bearer token from an `Authorization` header value.
///
/// Returns `None` when the header is absent/blank. Returns `Some("")` when the
/// header is a bare `Bearer` / `bearer` scheme with no token.
#[must_use]
pub fn bearer_from_authorization(authorization: Option<&str>) -> Option<String> {
    bearer_token(authorization).map(str::to_owned)
}

fn bearer_token(authorization: Option<&str>) -> Option<&str> {
    let raw = authorization?.trim();
    if raw.is_empty() {
        return None;
    }
    let rest = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .unwrap_or_else(|| {
            if raw.eq_ignore_ascii_case("bearer") {
                ""
            } else {
                raw
            }
        });
    Some(rest.trim())
}

/// Request-scoped bearer for forwarding into Actix admin calls.
static FORWARDED_BEARER: Mutex<Option<String>> = Mutex::new(None);

/// Sets the bearer used by admin API proxies for the current HTTP bridge call.
pub fn set_forwarded_bearer(token: Option<String>) {
    if let Ok(mut guard) = FORWARDED_BEARER.lock() {
        *guard = token;
    }
}

/// Clears the forwarded bearer after the bridge call.
pub fn clear_forwarded_bearer() {
    set_forwarded_bearer(None);
}

/// Reads the forwarded bearer, if any.
#[must_use]
pub fn forwarded_bearer() -> Option<String> {
    FORWARDED_BEARER.lock().ok().and_then(|guard| guard.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_allows_missing() {
        assert!(HttpAuthConfig::open().check_authorization(None).is_ok());
    }

    #[test]
    fn require_auth_needs_bearer() {
        let cfg = HttpAuthConfig {
            require_auth: true,
            http_token: None,
        };
        assert!(cfg.check_authorization(None).is_err());
        assert!(cfg.check_authorization(Some("Bearer tok")).is_ok());
    }

    #[test]
    fn http_token_must_match() {
        let cfg = HttpAuthConfig {
            require_auth: true,
            http_token: Some("secret".into()),
        };
        assert!(cfg.check_authorization(Some("Bearer secret")).is_ok());
        assert!(cfg.check_authorization(Some("Bearer other")).is_err());
    }

    #[test]
    fn bearer_parse() {
        assert_eq!(
            bearer_from_authorization(Some("Bearer abc")),
            Some("abc".into())
        );
        assert_eq!(
            bearer_from_authorization(Some("bearer xyz")),
            Some("xyz".into())
        );
        assert_eq!(bearer_from_authorization(Some("")), None);
        assert_eq!(
            bearer_from_authorization(Some("Bearer")),
            Some(String::new())
        );
        assert_eq!(
            bearer_from_authorization(Some("Bearer ")),
            Some(String::new())
        );
        assert_eq!(bearer_from_authorization(Some("   ")), None);
    }

    #[test]
    fn lowercase_bearer_and_empty_token() {
        let cfg = HttpAuthConfig {
            require_auth: true,
            http_token: None,
        };
        assert!(cfg.check_authorization(Some("bearer tok")).is_ok());
        assert!(cfg.check_authorization(Some("Bearer")).is_err());
        assert!(cfg.check_authorization(Some("bearer ")).is_err());
    }

    #[test]
    fn audience_from_env_shop_and_admin() {
        static ENV_LOCK: Mutex<()> = Mutex::new(());
        let _guard = ENV_LOCK.lock().expect("env lock");
        let previous = std::env::var(AUDIENCE_ENV).ok();
        // SAFETY: single-threaded under ENV_LOCK for this process key.
        unsafe {
            std::env::set_var(AUDIENCE_ENV, "shop");
        }
        assert_eq!(McpAudience::from_env(), McpAudience::Shop);
        unsafe {
            std::env::set_var(AUDIENCE_ENV, "SHOP");
        }
        assert_eq!(McpAudience::from_env(), McpAudience::Shop);
        unsafe {
            std::env::set_var(AUDIENCE_ENV, "admin");
        }
        assert_eq!(McpAudience::from_env(), McpAudience::Admin);
        unsafe {
            std::env::set_var(AUDIENCE_ENV, "ADMIN");
        }
        assert_eq!(McpAudience::from_env(), McpAudience::Admin);
        match previous {
            Some(value) => unsafe { std::env::set_var(AUDIENCE_ENV, value) },
            None => unsafe { std::env::remove_var(AUDIENCE_ENV) },
        }
    }

    #[test]
    fn forwarded_bearer_roundtrip() {
        clear_forwarded_bearer();
        assert_eq!(forwarded_bearer(), None);
        set_forwarded_bearer(Some("fwd".into()));
        assert_eq!(forwarded_bearer(), Some("fwd".into()));
        clear_forwarded_bearer();
        assert_eq!(forwarded_bearer(), None);
    }
}
