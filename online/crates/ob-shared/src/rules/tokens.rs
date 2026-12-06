//! API tokens: what a person may name one, and how long it may last.
use crate::error::Invalid;

/// The start of every API token's secret, so people (and secret scanners) know one when they see it.
pub const TOKEN_PREFIX: &str = "obo_";
pub const MAX_TOKEN_NAME: usize = 60;
/// How long a token lasts when the maker doesn't say.
pub const DEFAULT_TOKEN_DAYS: i64 = 90;
/// The longest a token may last, unless it never expires.
pub const MAX_TOKEN_DAYS: i64 = 365;

/// A token's name as stored: one line, trimmed, not empty, not too long.
pub fn token_name(value: &str) -> Result<String, Invalid> {
    let name = value.trim();
    if name.is_empty() {
        return Err(Invalid::on("name", "Name the token, such as the agent or computer that uses it."));
    }
    if name.contains(['\n', '\r']) {
        return Err(Invalid::on("name", "A token's name is one line."));
    }
    if name.chars().count() > MAX_TOKEN_NAME {
        return Err(Invalid::on("name", format!("A token's name has at most {MAX_TOKEN_NAME} characters.")));
    }
    Ok(name.to_string())
}

/// Days until a token expires: 1 to a year, or `None` for never.
pub fn token_days(days: Option<i64>) -> Result<Option<i64>, Invalid> {
    match days {
        Some(d) if !(1..=MAX_TOKEN_DAYS).contains(&d) => {
            Err(Invalid::on("expires_in_days", format!("A token lasts 1 to {MAX_TOKEN_DAYS} days, or never expires.")))
        }
        other => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_name_is_one_trimmed_line_of_at_most_sixty_characters() {
        assert_eq!(token_name("  Claude on my laptop ").unwrap(), "Claude on my laptop");
        assert_eq!(token_name(&"ع".repeat(60)).unwrap().chars().count(), 60);
        for bad in ["", "   ", "two\nlines", "a\rb"] {
            assert_eq!(token_name(bad).unwrap_err().field, Some("name"), "{bad:?}");
        }
        assert!(token_name(&"x".repeat(61)).is_err());
    }

    #[test]
    fn a_token_lasts_one_day_to_a_year_or_never_expires() {
        assert_eq!(token_days(None).unwrap(), None);
        assert_eq!(token_days(Some(1)).unwrap(), Some(1));
        assert_eq!(token_days(Some(365)).unwrap(), Some(365));
        for bad in [0, -1, 366] {
            assert_eq!(token_days(Some(bad)).unwrap_err().field, Some("expires_in_days"));
        }
    }
}
