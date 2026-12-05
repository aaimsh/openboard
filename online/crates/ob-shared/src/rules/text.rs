//! Text rules, with the Mac app's wording.
use crate::error::Invalid;
use crate::model::MAX_THEME_COLORS;

pub fn required_text(value: &str, field: &str) -> Result<String, Invalid> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(Invalid::new(format!("{field} cannot be empty.")));
    }
    Ok(trimmed.to_string())
}

pub fn validate_date(value: &str) -> Result<(), Invalid> {
    let invalid = || Invalid::new(format!("'{value}' is not a date in YYYY-MM-DD form."));
    let bytes = value.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes.iter().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return Err(invalid());
    }
    let year: u32 = value[0..4].parse().map_err(|_| invalid())?;
    let month: u32 = value[5..7].parse().map_err(|_| invalid())?;
    let day: u32 = value[8..10].parse().map_err(|_| invalid())?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return Err(invalid());
    }
    Ok(())
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Theme colors as stored: `#RRGGBB` in upper case, at most three.
pub fn normalized_theme_colors(colors: &[String]) -> Result<Vec<String>, Invalid> {
    if colors.len() > MAX_THEME_COLORS {
        return Err(Invalid::new(format!("A theme has at most {MAX_THEME_COLORS} colors.")));
    }
    colors
        .iter()
        .map(|color| {
            let color = color.trim().to_ascii_uppercase();
            let valid = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
            if valid { Ok(color) } else { Err(Invalid::new(format!("'{color}' is not a #RRGGBB color."))) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_dates() {
        for date in ["2026-01-31", "2024-02-29", "2000-02-29", "2026-12-01"] {
            assert!(validate_date(date).is_ok(), "{date}");
        }
    }

    #[test]
    fn rejects_malformed_or_impossible_dates() {
        for date in [
            "",
            "2026-1-01",
            "2026/01/01",
            "2026-13-01",
            "2026-00-10",
            "2025-02-29",
            "1900-02-29",
            "2026-04-31",
            "abcd-ef-gh",
        ] {
            assert!(validate_date(date).is_err(), "{date}");
        }
    }

    #[test]
    fn trims_required_text() {
        assert_eq!(required_text("  Launch  ", "Name").unwrap(), "Launch");
        assert!(required_text("   ", "Name").is_err());
    }

    #[test]
    fn theme_colors_are_hex_and_at_most_three() {
        assert_eq!(normalized_theme_colors(&[" #a1b2c3 ".into()]).unwrap(), vec!["#A1B2C3"]);
        assert!(normalized_theme_colors(&["red".into()]).is_err());
        assert!(normalized_theme_colors(&vec!["#000000".to_string(); 4]).is_err());
    }
}
