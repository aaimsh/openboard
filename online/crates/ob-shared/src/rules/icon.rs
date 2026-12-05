//! A project's icon, as the Mac app stores it: nothing (shown as a dot), one emoji, or a symbol
//! name (the Mac app's SF Symbols names, like `hammer.fill`, which the desktop client draws with
//! icons of its own).
use crate::error::Invalid;

/// The longest symbol name, in bytes.
pub const MAX_SYMBOL_NAME: usize = 64;

/// The icon as stored: trimmed; nothing, one emoji, or a symbol name.
pub fn normalized_icon(icon: &str) -> Result<String, Invalid> {
    let icon = icon.trim();
    if icon.is_empty() || is_emoji(icon) || is_symbol_name(icon) {
        Ok(icon.to_string())
    } else {
        Err(Invalid::on("icon", "An icon is one emoji or a symbol name like folder.fill."))
    }
}

/// Exactly one emoji (with its skin tone or flag, if any).
pub fn is_emoji(icon: &str) -> bool {
    !icon.is_empty() && emojis::get(icon).is_some()
}

/// Lowercase letters and digits in parts joined by dots, at most [`MAX_SYMBOL_NAME`] bytes.
pub fn is_symbol_name(icon: &str) -> bool {
    icon.len() <= MAX_SYMBOL_NAME
        && icon
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_icons_are_nothing_an_emoji_or_a_symbol_name() {
        for (given, stored) in [
            ("", ""),
            ("   ", ""),
            (" hammer.fill ", "hammer.fill"),
            ("folder", "folder"),
            ("doc.text", "doc.text"),
            ("square.grid.2x2.fill", "square.grid.2x2.fill"),
            ("building.2.fill", "building.2.fill"),
            ("chevron.left.forwardslash.chevron.right", "chevron.left.forwardslash.chevron.right"),
            ("🚀", "🚀"),
            ("🇸🇦", "🇸🇦"),
            ("👍🏽", "👍🏽"),
            ("❤️", "❤️"),
            ("☕", "☕"),
            ("👩‍💻", "👩‍💻"),
        ] {
            assert_eq!(normalized_icon(given).as_deref(), Ok(stored), "{given:?}");
        }
        let long = "a".repeat(MAX_SYMBOL_NAME + 1);
        for bad in [
            "Hammer",
            "hammer..fill",
            ".fill",
            "hammer.",
            "ham mer",
            "ham-mer",
            long.as_str(),
            "🚀🚀",
            "x🚀",
            "<b>",
            "ك",
        ] {
            let err = normalized_icon(bad).unwrap_err();
            assert_eq!(err.field, Some("icon"), "{bad:?}");
        }
        assert!(is_symbol_name(&"a".repeat(MAX_SYMBOL_NAME)));
    }
}
