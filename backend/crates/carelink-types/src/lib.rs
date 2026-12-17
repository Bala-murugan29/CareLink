//! Shared domain enums, wire DTOs, error contracts, A2A payloads, and masking helpers.
//!
//! All JSON contracts use `snake_case`, UUIDv7 strings, RFC 3339 UTC timestamps,
//! and integer minor currency units (paise) paired with an ISO currency code.

pub mod a2a;
pub mod enums;
pub mod error;
pub mod models;
pub mod rules;

pub use a2a::*;
pub use enums::*;
pub use error::*;
pub use models::*;
pub use rules::*;

pub const DEFAULT_CURRENCY: &str = "INR";

/// Returns a masked policy number suitable for UI banners and logs (e.g. `POL12****89`).
pub fn mask_policy_number(raw: &str) -> String {
    let trimmed = raw.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        return "*".repeat(chars.len());
    }
    if chars.len() <= 7 {
        let prefix: String = chars[..2].iter().collect();
        let suffix: String = chars[chars.len() - 2..].iter().collect();
        return format!("{prefix}****{suffix}");
    }
    let prefix: String = chars[..5].iter().collect();
    let suffix: String = chars[chars.len() - 2..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// Returns masked phone digits (keeps last 4 digits only).
pub fn mask_phone(raw: &str) -> String {
    let digits: Vec<char> = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() <= 4 {
        return "****".to_string();
    }
    let last4: String = digits[digits.len() - 4..].iter().collect();
    format!("******{last4}")
}

/// Extracts uppercase initials for compact cards (e.g. `"Anil Kumar"` -> `"AK"`).
pub fn patient_initials(full_name: &str) -> String {
    let parts: Vec<char> = full_name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphabetic()))
        .map(|c| c.to_ascii_uppercase())
        .take(2)
        .collect();
    if parts.is_empty() {
        "PT".to_string()
    } else {
        parts.into_iter().collect()
    }
}

/// Returns a masked patient display label (e.g. `"Anil Kumar"` -> `"A. K****"`).
pub fn mask_patient_name(full_name: &str) -> String {
    let words: Vec<&str> = full_name.split_whitespace().collect();
    if words.is_empty() {
        return "Patient".to_string();
    }
    let first_initial = words[0]
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_default();
    if words.len() == 1 {
        return format!("{first_initial}****");
    }
    let last = words[words.len() - 1];
    let last_initial = last
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_default();
    format!("{first_initial}. {last_initial}****")
}

/// Normalizes a patient name for blind indexing and deterministic matching.
pub fn normalize_identifier(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase()
}
