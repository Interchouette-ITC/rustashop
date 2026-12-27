//! Product media (images) metadata and validation.

use serde::{Deserialize, Serialize};

/// Maximum accepted upload size in bytes (5 MiB).
pub const MEDIA_MAX_BYTES: usize = 5 * 1024 * 1024;

/// Maximum alt text length in characters.
pub const MEDIA_ALT_MAX_CHARS: usize = 250;

/// Image MIME types accepted for product media.
pub const MEDIA_MIME_TYPES: [&str; 4] = ["image/jpeg", "image/png", "image/webp", "image/gif"];

/// One product image metadata row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductMedia {
    /// Stable identifier.
    pub id: String,
    /// Owning product id.
    pub product_id: String,
    /// File name inside the media directory.
    pub storage_key: String,
    /// Detected image MIME type.
    pub mime_type: String,
    /// File size in bytes.
    pub byte_size: i64,
    /// Optional alternative text.
    pub alt_text: Option<String>,
    /// Display order (ascending).
    pub position: i32,
    /// Whether this image is the product cover.
    pub is_cover: bool,
}

/// Input for inserting a product image row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProductMedia {
    /// Owning product id.
    pub product_id: String,
    /// File name inside the media directory.
    pub storage_key: String,
    /// Detected image MIME type.
    pub mime_type: String,
    /// File size in bytes.
    pub byte_size: i64,
    /// Optional alternative text.
    pub alt_text: Option<String>,
    /// Request this image as cover (the first image is always the cover).
    pub is_cover: bool,
}

/// Partial update of a product image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateProductMedia {
    /// `Some(None)` clears the alt text.
    pub alt_text: Option<Option<String>>,
    /// `Some(true)` makes this image the cover.
    pub is_cover: Option<bool>,
}

/// Detects a supported image type from magic bytes.
#[must_use]
pub fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// File extension for a supported image MIME type.
#[must_use]
pub fn media_extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    }
}

/// Normalizes and validates optional alt text.
///
/// # Errors
///
/// Returns a message when the text exceeds [`MEDIA_ALT_MAX_CHARS`].
pub fn validate_alt_text(alt: Option<&str>) -> Result<Option<String>, String> {
    let Some(alt) = alt.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if alt.chars().count() > MEDIA_ALT_MAX_CHARS {
        return Err(format!(
            "alt_text must be at most {MEDIA_ALT_MAX_CHARS} characters"
        ));
    }
    Ok(Some(alt.to_owned()))
}

/// Picks the cover image, falling back to the first image in display order.
#[must_use]
pub fn cover_media(items: &[ProductMedia]) -> Option<&ProductMedia> {
    items
        .iter()
        .find(|item| item.is_cover)
        .or_else(|| items.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media(id: &str, cover: bool) -> ProductMedia {
        ProductMedia {
            id: id.to_owned(),
            product_id: "p".to_owned(),
            storage_key: format!("{id}.png"),
            mime_type: "image/png".to_owned(),
            byte_size: 1,
            alt_text: None,
            position: 0,
            is_cover: cover,
        }
    }

    #[test]
    fn detects_supported_magic_bytes() {
        assert_eq!(
            detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(
            detect_image_mime(b"\x89PNG\r\n\x1a\n...."),
            Some("image/png")
        );
        assert_eq!(detect_image_mime(b"GIF89a.."), Some("image/gif"));
        assert_eq!(detect_image_mime(b"GIF87a.."), Some("image/gif"));
        assert_eq!(
            detect_image_mime(b"RIFF\0\0\0\0WEBPVP8 "),
            Some("image/webp")
        );
        assert_eq!(detect_image_mime(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(detect_image_mime(b"RIFF"), None);
        assert_eq!(detect_image_mime(b"<svg></svg>"), None);
        assert_eq!(detect_image_mime(b""), None);
    }

    #[test]
    fn maps_extensions() {
        assert_eq!(media_extension("image/png"), "png");
        assert_eq!(media_extension("image/webp"), "webp");
        assert_eq!(media_extension("image/gif"), "gif");
        assert_eq!(media_extension("image/jpeg"), "jpg");
    }

    #[test]
    fn validates_alt_text() {
        assert_eq!(validate_alt_text(None), Ok(None));
        assert_eq!(validate_alt_text(Some("   ")), Ok(None));
        assert_eq!(
            validate_alt_text(Some(" Front ")),
            Ok(Some("Front".to_owned()))
        );
        assert!(validate_alt_text(Some(&"x".repeat(MEDIA_ALT_MAX_CHARS + 1))).is_err());
    }

    #[test]
    fn picks_cover_or_first() {
        assert!(cover_media(&[]).is_none());
        let items = vec![media("a", false), media("b", true)];
        assert_eq!(cover_media(&items).map(|m| m.id.as_str()), Some("b"));
        let items = vec![media("a", false), media("b", false)];
        assert_eq!(cover_media(&items).map(|m| m.id.as_str()), Some("a"));
    }
}
