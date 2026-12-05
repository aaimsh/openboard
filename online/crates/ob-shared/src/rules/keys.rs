//! Project keys: `WEB` in `WEB-12`. Unique per workspace.
use crate::error::Invalid;

/// Initials of a multi-word name, else the first three letters: "Personal Website" -> "PW", "Website" -> "WEB".
pub fn suggested_key(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let raw: String = match words.as_slice() {
        [] => String::new(),
        [word] => word.chars().take(3).collect(),
        words => words.iter().filter_map(|word| word.chars().next()).collect(),
    };
    let key: String = raw.to_ascii_uppercase().chars().take(5).collect();
    if key.starts_with(|c: char| c.is_ascii_alphabetic()) { key } else { "PRJ".to_string() }
}

pub fn normalized_key(value: &str) -> Result<String, Invalid> {
    let key = value.trim().to_ascii_uppercase();
    let valid = (1..=5).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric());
    if valid {
        Ok(key)
    } else {
        Err(Invalid::on("key", "A project key is 1 to 5 letters or digits and starts with a letter."))
    }
}

/// `wanted` if no other project uses it, else `wanted` with the smallest free number added, kept to
/// five characters ("WEB" -> "WEB2"; "ABCDE" -> "ABCD2").
pub fn unique_key(wanted: &str, taken: &dyn Fn(&str) -> bool) -> String {
    if !taken(wanted) {
        return wanted.to_string();
    }
    for n in 2u32.. {
        let suffix = n.to_string();
        let stem: String = wanted.chars().take(5 - suffix.len()).collect();
        let key = format!("{stem}{suffix}");
        if !taken(&key) {
            return key;
        }
    }
    unreachable!()
}

/// `WEB-12` -> ("WEB", 12).
pub fn parse_ref(value: &str) -> Option<(String, i64)> {
    let (key, number) = value.trim().rsplit_once('-')?;
    let key = normalized_key(key).ok()?;
    let number: i64 = number.parse().ok().filter(|n| *n > 0)?;
    Some((key, number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_keys_from_names() {
        assert_eq!(suggested_key("Personal Website"), "PW");
        assert_eq!(suggested_key("website"), "WEB");
        assert_eq!(suggested_key("A b c d e f g"), "ABCDE");
        assert_eq!(suggested_key("Ремонт"), "PRJ");
        assert_eq!(suggested_key("2026 plans"), "PRJ");
    }

    #[test]
    fn validates_keys() {
        assert_eq!(normalized_key(" web2 ").unwrap(), "WEB2");
        for bad in ["", "TOOLONG", "2WEB", "WE-B"] {
            assert!(normalized_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unique_keys_add_the_smallest_free_number() {
        let taken = ["WEB", "WEB2", "ABCDE"];
        let is_taken = |k: &str| taken.contains(&k);
        assert_eq!(unique_key("APP", &is_taken), "APP");
        assert_eq!(unique_key("WEB", &is_taken), "WEB3");
        assert_eq!(unique_key("ABCDE", &is_taken), "ABCD2");
    }

    #[test]
    fn parses_task_refs() {
        assert_eq!(parse_ref("web-12"), Some(("WEB".into(), 12)));
        assert_eq!(parse_ref("WEB-0"), None);
        assert_eq!(parse_ref("WEB12"), None);
    }
}
