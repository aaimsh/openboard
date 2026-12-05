//! A project's look: its glyph (its icon on its first two colors, as in the prototype), the
//! header's tint (the prototype's), and its theme over the sidebar and window (the Mac app's
//! `ThemeBackground`: a light or dark base, the colors from top to bottom, and grain).
use std::sync::{Arc, OnceLock};

use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, App, Background, Bounds, Corners, Hsla, Image, ImageFormat, InteractiveElement, IntoElement,
    ParentElement, Pixels, Rgba, Styled, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px, size, svg,
};
use ob_shared::model::ThemeMode;
use ob_shared::records::{ProjectRecord, Theme};

use super::style::{self, hex, named};
use crate::icons::{self, Glyph};
use crate::text::label;

/// A color moved toward `other` by `t`, channel by channel.
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: lerp(a.r, b.r), g: lerp(a.g, b.g), b: lerp(a.b, b.b), a: lerp(a.a, b.a) }.into()
}

/// The theme's colors (`#RRGGBB`), or the project color when it has none.
pub fn colors(color: &str, theme: &Theme) -> Vec<Hsla> {
    let parsed: Vec<Hsla> = theme
        .colors
        .iter()
        .filter(|c| c.len() == 7 && c.starts_with('#') && u32::from_str_radix(&c[1..], 16).is_ok())
        .map(|c| named(c))
        .collect();
    if parsed.is_empty() { vec![named(color)] } else { parsed }
}

/// Three stops, so any theme blends the same way: one color three times, two with their mix
/// between, three as they are.
pub fn stops(colors: &[Hsla]) -> [Hsla; 3] {
    match colors {
        [] => [named("gray"); 3],
        [a] => [*a; 3],
        [a, b] => [*a, mix(*a, *b, 0.5), *b],
        [a, b, c, ..] => [*a, *b, *c],
    }
}

/// The project's glyph: its icon in white on its first two colors.
pub fn glyph(p: &ProjectRecord, theme: &Theme, size: f32) -> AnyElement {
    let cs = colors(&p.color, theme);
    let (from, to) = (cs[0], cs.get(1).copied().unwrap_or(cs[0]));
    let white = hex(0xffffff);
    let tile = div()
        .flex_none()
        .size(px(size))
        .rounded(px(size * 0.28))
        .bg(linear_gradient(135., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
        .text_color(white)
        .flex()
        .items_center()
        .justify_center();
    match icons::glyph(&p.icon, &p.key) {
        Glyph::Dot => tile.child(div().size(px((size * 0.28).max(4.))).rounded_full().bg(white)),
        Glyph::Emoji(e) => tile.text_size(px(size * 0.62)).child(label(e)),
        Glyph::Icon(path) => tile.child(svg().path(path).size(px(size * 0.62)).text_color(white)),
        Glyph::Letter(l) => tile.text_size(px(size * 0.5)).font_weight(gpui_kit::FontWeight::BOLD).child(label(l)),
    }
    .into_any_element()
}

/// The project header's tint: its first color, faint, fading out by 60 % of the width.
pub fn header_tint(p: &ProjectRecord, theme: &Theme) -> Background {
    let first = colors(&p.color, theme)[0];
    linear_gradient(90., linear_color_stop(first.opacity(24. / 255.), 0.), linear_color_stop(first.opacity(0.), 0.6))
}

/// A project theme as the window draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub stops: [Hsla; 3],
    pub mode: ThemeMode,
    /// 0 to 1.
    pub intensity: f32,
    /// 0 to 1.
    pub grain: f32,
}

impl Tint {
    pub fn of(p: &ProjectRecord, theme: &Theme) -> Tint {
        Tint {
            stops: stops(&colors(&p.color, theme)),
            mode: theme.mode,
            intensity: theme.intensity.clamp(0, 100) as f32 / 100.,
            grain: theme.grain.clamp(0, 100) as f32 / 100.,
        }
    }

    /// Whether the sidebar draws dark: a light or dark theme says so; Auto follows the app.
    pub fn sidebar_dark(&self, app_dark: bool) -> bool {
        match self.mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::Auto => app_dark,
        }
    }

    /// How strongly the colors show: on the sidebar, from a light tint at no intensity to almost
    /// solid; behind the content (`wash`), much fainter.
    pub fn strength(&self, wash: bool, dark: bool) -> f32 {
        if wash {
            self.intensity * if dark { 0.55 } else { 0.7 } * 0.22
        } else {
            (0.25 + 0.55 * self.intensity) * if dark { 0.8 } else { 1. }
        }
    }

    /// The light or dark ground under the sidebar's colors, and how opaque it is.
    pub fn base(&self, dark: bool) -> (Hsla, f32) {
        let white = |w: f32| Hsla { h: 0., s: 0., l: w, a: 1. };
        let base = match self.mode {
            ThemeMode::Light => white(0.965),
            ThemeMode::Dark => white(0.13),
            ThemeMode::Auto => white(if dark { 0.13 } else { 0.965 }),
        };
        (base, 0.92 * self.intensity)
    }

    pub fn grain_opacity(&self, wash: bool, dark: bool) -> f32 {
        self.grain * if dark { 0.08 } else { 0.14 } * if wash { 0.5 } else { 1. }
    }
}

/// The layers behind the sidebar (`wash` false) or the content (`wash` true), to put first in a
/// relative container: they fill it and take no clicks.
pub fn layers(t: &Tint, wash: bool, dark: bool) -> AnyElement {
    let strength = t.strength(wash, dark);
    let half = |from: Hsla, to: Hsla| {
        div().flex_1().bg(linear_gradient(
            180.,
            linear_color_stop(from.opacity(strength), 0.),
            linear_color_stop(to.opacity(strength), 1.),
        ))
    };
    let (base, base_opacity) = t.base(dark);
    let grain = t.grain_opacity(wash, dark);
    div()
        .id(if wash { "theme-tint-window" } else { "theme-tint-sidebar" })
        .test_support()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .when(!wash, |d| d.child(div().absolute().inset_0().bg(base.opacity(base_opacity))))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .child(half(t.stops[0], t.stops[1]))
                .child(half(t.stops[1], t.stops[2])),
        )
        .when(grain > 0. && strength > 0., |d| d.child(grain_layer(dark).opacity(grain)))
        .into_any_element()
}

/// Fixed noise, the Mac app's: a 128 pt tile of seeded random grays (so screenshots repeat),
/// darkening in light (multiply) and lightening in dark.
fn grain_image(dark: bool) -> Arc<Image> {
    static LIGHT: OnceLock<Arc<Image>> = OnceLock::new();
    static DARK: OnceLock<Arc<Image>> = OnceLock::new();
    let cell = if dark { &DARK } else { &LIGHT };
    cell.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Pnm, grain_pam(dark)))).clone()
}

/// The grain as a PAM image (gray and alpha): black whose alpha darkens as multiply would, or
/// white for dark.
pub fn grain_pam(dark: bool) -> Vec<u8> {
    const SIDE: usize = 256;
    let mut out = format!("P7\nWIDTH {SIDE}\nHEIGHT {SIDE}\nDEPTH 2\nMAXVAL 255\nTUPLTYPE GRAYSCALE_ALPHA\nENDHDR\n")
        .into_bytes();
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..SIDE * SIDE {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let noise = (state >> 56) as u8;
        if dark {
            out.extend([255, noise]);
        } else {
            out.extend([0, 255 - noise]);
        }
    }
    out
}

/// The grain image tiled over its container, 128 px a tile.
fn grain_layer(dark: bool) -> gpui_kit::Div {
    let image = grain_image(dark);
    div().absolute().inset_0().child(
        canvas(
            move |_, window: &mut Window, cx: &mut App| image.use_render_image(window, cx),
            |bounds: Bounds<Pixels>, render, window: &mut Window, _| {
                let Some(render) = render else { return };
                let tile = px(128.);
                let mut y = bounds.origin.y;
                while y < bounds.origin.y + bounds.size.height {
                    let mut x = bounds.origin.x;
                    while x < bounds.origin.x + bounds.size.width {
                        let at = Bounds { origin: point(x, y), size: size(tile, tile) };
                        let _ = window.paint_image(bounds, at, Corners::default(), render.clone(), 0, false);
                        x += tile;
                    }
                    y += tile;
                }
            },
        )
        .size_full(),
    )
}

/// The workspace's glyph (and the sign-in screen's): a letter on a named color.
pub fn letter_glyph(text: &str, color: &str, size: f32) -> AnyElement {
    style::project_glyph(text, color, size).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(colors: &[&str], mode: ThemeMode, intensity: i64, grain: i64) -> Theme {
        Theme { colors: colors.iter().map(|c| c.to_string()).collect(), mode, intensity, grain }
    }

    #[test]
    fn a_theme_has_three_stops_and_falls_back_to_the_project_color() {
        let none = theme(&[], ThemeMode::Auto, 50, 0);
        assert_eq!(colors("teal", &none), vec![named("teal")]);
        let one = theme(&["#E86FA8"], ThemeMode::Auto, 50, 0);
        assert_eq!(stops(&colors("red", &one)), [hex(0xe86fa8); 3]);
        let two = stops(&colors("indigo", &theme(&["#000000", "#FFFFFF"], ThemeMode::Auto, 50, 0)));
        assert_eq!(two[0], hex(0x000000));
        assert_eq!(two[2], hex(0xffffff));
        let mid: Rgba = two[1].into();
        assert!((mid.r - 0.5).abs() < 0.01 && (mid.g - 0.5).abs() < 0.01, "the mix between: {mid:?}");
        let bad = theme(&["teal", "#12345"], ThemeMode::Auto, 50, 0);
        assert_eq!(colors("blue", &bad), vec![named("blue")], "only #RRGGBB counts");
    }

    #[test]
    fn the_sidebar_and_window_tint_follow_the_mac_apps_formula() {
        let p = ProjectRecord {
            id: uuid::Uuid::nil(),
            key: "WEB".into(),
            name: "Website".into(),
            notes: String::new(),
            icon: String::new(),
            color: "teal".into(),
            theme: theme(&["#3D8BF2"], ThemeMode::Auto, 50, 40),
            visibility: ob_shared::model::Visibility::Open,
            position: "a".into(),
            created_at: chrono::Utc::now(),
            archived_at: None,
        };
        let t = Tint::of(&p, &p.theme);
        assert_eq!((t.intensity, t.grain), (0.5, 0.4));
        // Sidebar: 0.25 + 0.55 × intensity, less in dark; the base at 0.92 × intensity.
        assert!((t.strength(false, false) - 0.525).abs() < 1e-6);
        assert!((t.strength(false, true) - 0.42).abs() < 1e-6);
        assert!((t.base(false).1 - 0.46).abs() < 1e-6);
        assert_eq!(t.base(false).0.l, 0.965);
        assert_eq!(t.base(true).0.l, 0.13);
        // Window: 0.22 × intensity × 0.7, or 0.55 in dark.
        assert!((t.strength(true, false) - 0.077).abs() < 1e-6);
        assert!((t.strength(true, true) - 0.0605).abs() < 1e-6);
        // Grain: 0.14 (light) or 0.08 (dark), half behind the content.
        assert!((t.grain_opacity(false, false) - 0.056).abs() < 1e-6);
        assert!((t.grain_opacity(true, true) - 0.016).abs() < 1e-6);
        // A light or dark theme draws the sidebar light or dark whatever the app is.
        assert!(!Tint { mode: ThemeMode::Light, ..t.clone() }.sidebar_dark(true));
        assert!(Tint { mode: ThemeMode::Dark, ..t.clone() }.sidebar_dark(false));
        assert!(t.sidebar_dark(true) && !t.sidebar_dark(false), "Auto follows the app");
        assert_eq!(Tint { mode: ThemeMode::Dark, ..t.clone() }.base(false).0.l, 0.13);
    }

    /// `fg` over `ground`, by `fg`'s alpha.
    fn over(ground: Rgba, fg: Hsla) -> Rgba {
        let fg: Rgba = fg.into();
        let lerp = |x: f32, y: f32| x + (y - x) * fg.a;
        Rgba { r: lerp(ground.r, fg.r), g: lerp(ground.g, fg.g), b: lerp(ground.b, fg.b), a: 1. }
    }

    /// WCAG's contrast ratio of two opaque colors.
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let lum = |c: Rgba| {
            let ch = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn on_a_theme_the_sidebars_grey_text_shows_on_every_color_of_the_demos_themes() {
        // The demo's five themes (samples/sample-data.json), with the app light and dark.
        let demo = [
            (vec!["#6E5BF0", "#C45BD8"], ThemeMode::Auto, 60, "indigo"),
            (vec!["#3D8BF2", "#5FD3C6"], ThemeMode::Auto, 50, "teal"),
            (vec!["#F2A65A", "#F2D16B", "#E8736B"], ThemeMode::Light, 45, "orange"),
            (vec!["#E86FA8"], ThemeMode::Auto, 55, "red"),
            (vec![], ThemeMode::Dark, 30, "gray"),
        ];
        for (cs, mode, intensity, color) in demo {
            let th = theme(&cs, mode, intensity, 0);
            let t = Tint { stops: stops(&colors(color, &th)), mode, intensity: intensity as f32 / 100., grain: 0. };
            for app_dark in [false, true] {
                let dark = t.sidebar_dark(app_dark);
                style::with_side(dark, true, || {
                    let (base, base_opacity) = t.base(dark);
                    let under = over(style::side().into(), base.opacity(base_opacity));
                    for stop in t.stops {
                        let ground = over(under, stop.opacity(t.strength(false, dark)));
                        let (note, count) = (over(ground, style::mute()), over(ground, style::faint()));
                        assert!(
                            contrast(note, ground) >= 3.,
                            "notes on {cs:?} (dark {dark}): {}",
                            contrast(note, ground)
                        );
                        assert!(
                            contrast(count, ground) >= 2.,
                            "counts on {cs:?} (dark {dark}): {}",
                            contrast(count, ground)
                        );
                    }
                });
            }
        }
        // Without a theme the greys are the prototype's.
        style::with_side(false, false, || {
            assert_eq!((style::mute(), style::faint()), (hex(0x6b6b76), hex(0xa1a1aa)));
        });
    }

    #[test]
    fn grain_is_a_fixed_gray_and_alpha_image() {
        let light = grain_pam(false);
        assert!(
            light.starts_with(b"P7\nWIDTH 256\nHEIGHT 256\nDEPTH 2\nMAXVAL 255\nTUPLTYPE GRAYSCALE_ALPHA\nENDHDR\n")
        );
        assert_eq!(grain_pam(false), light, "the same noise every time");
        let header = light.len() - 256 * 256 * 2;
        assert!(light[header..].chunks(2).all(|px| px[0] == 0), "black in light");
        assert!(grain_pam(true)[header..].chunks(2).all(|px| px[0] == 255), "white in dark");
    }
}
