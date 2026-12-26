//! Deterministic visual placeholder helpers shared by Serenade shop pages.

const TONE_COUNT: usize = 6;

/// Returns a deterministic 1-2 character monogram for a product name.
pub fn product_monogram(seed: &str) -> String {
    let words: Vec<&str> = seed.split_whitespace().filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "R".to_owned(),
        [only] => only.chars().take(2).collect::<String>().to_uppercase(),
        [first, second, ..] => {
            let mut out = String::new();
            if let Some(ch) = first.chars().next() {
                out.push(ch);
            }
            if let Some(ch) = second.chars().next() {
                out.push(ch);
            }
            out.to_uppercase()
        }
    }
}

/// Returns a deterministic visual placeholder class name.
pub fn product_visual_class(seed: &str) -> String {
    let mut hash: u32 = 0;
    for byte in seed.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(byte));
    }
    format!("rs-visual rs-visual--tone-{}", (hash as usize) % TONE_COUNT)
}
