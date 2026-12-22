#![forbid(unsafe_code)]

//! Redaction utilities. Diagnostics never collect cookies, tokens, or hardware identifiers.

pub mod export;

/// Redacts exact known secret values before a line enters any log or export.
pub fn redact_known_secrets(input: &str, secrets: &[&str]) -> String {
    let mut output = input.to_owned();
    for secret in secrets.iter().filter(|value| !value.is_empty()) {
        output = output.replace(secret, "[REDACTED]");
    }
    output
}

/// Replaces common credential-shaped values in text. Callers must also supply user-specific
/// paths and identifiers as exact values because those cannot be reliably guessed.
pub fn redact_patterns(input: &str) -> String {
    let mut output = input.to_owned();
    for marker in [
        "ROBLOSECURITY=",
        "Authorization: Bearer ",
        "access_token=",
        "refresh_token=",
    ] {
        output = redact_value_after_marker(&output, marker);
    }
    output
}

fn redact_value_after_marker(input: &str, marker: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut remaining = input;
    while let Some(index) = remaining.find(marker) {
        let split = index + marker.len();
        output.push_str(&remaining[..split]);
        output.push_str("[REDACTED]");
        remaining = &remaining[split..];
        let end = remaining
            .find(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == ';')
            .unwrap_or(remaining.len());
        remaining = &remaining[end..];
    }
    output.push_str(remaining);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_secret_is_removed() {
        let secret = "synthetic-cookie-value";
        let output = redact_known_secrets("cookie=synthetic-cookie-value", &[secret]);
        assert!(!output.contains(secret));
        assert!(output.contains("[REDACTED]"));
    }

    #[test]
    fn token_patterns_are_removed() {
        let output =
            redact_patterns("Authorization: Bearer synthetic-token access_token=another-token");
        assert!(!output.contains("synthetic-token"));
        assert!(!output.contains("another-token"));
    }
}
