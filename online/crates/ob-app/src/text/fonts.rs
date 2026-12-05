//! The bundled font, IBM Plex Sans Arabic (SIL Open Font License 1.1, see assets/fonts/OFL.txt).
//! It covers Arabic and Latin, so the app looks the same on every system and Arabic shows even
//! where the system has no Arabic font.

pub const FAMILY: &str = "IBM Plex Sans Arabic";

pub fn bundled() -> Vec<&'static [u8]> {
    vec![
        include_bytes!("../../assets/fonts/IBMPlexSansArabic-Regular.ttf"),
        include_bytes!("../../assets/fonts/IBMPlexSansArabic-Medium.ttf"),
        include_bytes!("../../assets/fonts/IBMPlexSansArabic-SemiBold.ttf"),
        include_bytes!("../../assets/fonts/IBMPlexSansArabic-Bold.ttf"),
    ]
}
