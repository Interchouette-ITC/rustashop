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
        let Some(raw) = authorization.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("missing Authorization");
        };
        let token = raw
            .strip_prefix("Bearer ")
            .or_else(|| raw.strip_prefix("bearer "))
            .unwrap_or(raw)
            .trim();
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
#[must_use]
pub fn bearer_from_authorization(authorization: Option<&str>) -> Option<String> {
    let raw = authorization?.trim();
    if raw.is_empty() {
        return None;
    }
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .unwrap_or(raw)
        .trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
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
        assert_eq!(bearer_from_authorization(Some("")), None);
    }
}
