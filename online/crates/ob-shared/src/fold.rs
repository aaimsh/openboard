//! Search folding: the text stored in `*_norm` columns and the query are folded the same way, so
//! matching ignores case, Arabic marks and letter forms, and the digit script.
use unicode_normalization::UnicodeNormalization;

pub fn fold(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            // Tashkeel and Quranic marks, superscript alef, tatweel.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | '\u{0640}' => None,
            'آ' | 'أ' | 'إ' | 'ٱ' => Some('ا'),
            'ى' => Some('ي'),
            'ة' => Some('ه'),
            '٠'..='٩' => char::from_digit(c as u32 - '٠' as u32, 10),
            '۰'..='۹' => char::from_digit(c as u32 - '۰' as u32, 10),
            _ => Some(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_tashkeel_tatweel_alef_yaa_taa_marbuta_and_digits() {
        assert_eq!(fold("مُحَمَّد"), "محمد");
        assert_eq!(fold("عـــربي"), "عربي");
        assert_eq!(fold("أحمد إلى آخر ٱلكتاب"), fold("احمد الي اخر الكتاب"));
        assert_eq!(fold("مدرسة"), "مدرسه");
        assert_eq!(fold("مستشفى"), "مستشفي");
        assert_eq!(fold("٢٠٢٦ و ۱۲"), "2026 و 12");
        assert_eq!(fold("WEB-12 Ünïcode"), "web-12 ünïcode");
        assert_eq!(fold("ﻻ"), "لا");
    }
}
