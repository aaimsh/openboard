//! The theme editor, the Mac app's (Arc's): a panel beside the sidebar over a window that isn't
//! dimmed, so every change shows on the sidebar and window at once. Closing it saves.
//!
//! - Top: an Auto, Light or Dark sidebar. The editor turns light or dark with it.
//! - Field: up to three color handles. The angle around the center picks the hue, the distance
//!   from it the saturation. The big handle turns the whole set, so the colors stay in harmony;
//!   the small ones move alone. Plus adds a matching color, minus removes the selected one.
//! - Swatches: vivid, pastel and neutral pages. A swatch recolors every handle and keeps their
//!   spacing. The empty ring turns the tint off.
//! - The wave slider: how strongly the theme tints. The dial: grain.
use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    App, Bounds, Context, DispatchPhase, ElementId, Entity, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, Rgba,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px, size, svg,
};
use ob_shared::model::ThemeMode;
use ob_shared::records::{ProjectRecord, Theme};
use uuid::Uuid;

use super::style::{self, Clickable, named};
use crate::icons;
use crate::state::ui::Ui;

/// A color as hue, saturation and brightness, each 0 to 1, kept as `#RRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsb {
    pub hue: f64,
    pub saturation: f64,
    pub brightness: f64,
}

impl Hsb {
    pub fn new(hue: f64, saturation: f64, brightness: f64) -> Self {
        Self { hue, saturation, brightness }
    }

    pub fn from_hex(hex: &str) -> Option<Hsb> {
        let digits = hex.strip_prefix('#').unwrap_or(hex);
        if digits.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(digits, 16).ok()?;
        let byte = |shift: u32| ((v >> shift) & 0xff) as f64 / 255.;
        Some(Self::from_rgb(byte(16), byte(8), byte(0)))
    }

    pub fn from_hsla(c: Hsla) -> Hsb {
        let rgb: Rgba = c.into();
        Self::from_rgb(rgb.r as f64, rgb.g as f64, rgb.b as f64)
    }

    fn from_rgb(r: f64, g: f64, b: f64) -> Hsb {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let saturation = if max == 0. { 0. } else { delta / max };
        let hue = if delta == 0. {
            0.
        } else if max == r {
            ((g - b) / delta).rem_euclid(6.) / 6.
        } else if max == g {
            ((b - r) / delta + 2.) / 6.
        } else {
            ((r - g) / delta + 4.) / 6.
        };
        Hsb { hue, saturation, brightness: max }
    }

    fn rgb(&self) -> (f64, f64, f64) {
        let h = self.hue.rem_euclid(1.) * 6.;
        let (s, v) = (self.saturation.clamp(0., 1.), self.brightness.clamp(0., 1.));
        let c = v * s;
        let x = c * (1. - (h % 2. - 1.).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = v - c;
        (r + m, g + m, b + m)
    }

    pub fn hex(&self) -> String {
        let (r, g, b) = self.rgb();
        let byte = |c: f64| (c.clamp(0., 1.) * 255.).round() as u8;
        format!("#{:02X}{:02X}{:02X}", byte(r), byte(g), byte(b))
    }

    pub fn color(&self) -> Hsla {
        let (r, g, b) = self.rgb();
        Rgba { r: r as f32, g: g as f32, b: b as f32, a: 1. }.into()
    }
}

/// The swatch pages: vivid, pastel and neutral, the Mac app's.
pub const SWATCHES: [&[&str]; 3] = [
    &["#E5484D", "#F76B15", "#FFC53D", "#46A758", "#12A594", "#0090FF", "#3E63DD", "#8E4EC6", "#D6409F"],
    &["#F4C2C2", "#F8D5B5", "#F6E7A8", "#C8E6C0", "#B8E3DC", "#BBD8F2", "#C9C8F2", "#DCC6EE", "#F1C4DD"],
    &["#FFFFFF", "#E4E4E4", "#C4C4C4", "#9C9C9C", "#747474", "#4E4E4E", "#2C2C2C", "#000000"],
];
pub const PAGE_NAMES: [&str; 3] = ["Vivid", "Pastel", "Neutral"];
/// The page that starts with the empty ring.
const NEUTRAL: usize = 2;

/// What the editor holds while it is open: the handles, and the rest of the theme.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeDraft {
    pub handles: Vec<Hsb>,
    pub selected: usize,
    pub mode: ThemeMode,
    pub intensity: i64,
    pub grain: i64,
    /// The theme's colors as stored; replaced by the handles once one moves.
    colors: Vec<String>,
    touched: bool,
}

impl ThemeDraft {
    /// The project's theme, its handles from its colors (the project color when it has none).
    pub fn of(p: &ProjectRecord, theme: &Theme) -> Self {
        let mut handles: Vec<Hsb> = theme.colors.iter().filter_map(|c| Hsb::from_hex(c)).collect();
        if handles.is_empty() {
            handles.push(Hsb::from_hsla(named(&p.color)));
        }
        Self {
            handles,
            selected: 0,
            mode: theme.mode,
            intensity: theme.intensity.clamp(0, 100),
            grain: theme.grain.clamp(0, 100),
            colors: theme.colors.clone(),
            touched: false,
        }
    }

    /// The theme to show and save: the handles' colors once they changed, else the stored ones.
    pub fn theme(&self) -> Theme {
        let colors = if self.touched { self.handles.iter().map(Hsb::hex).collect() } else { self.colors.clone() };
        Theme { colors, mode: self.mode, intensity: self.intensity, grain: self.grain }
    }

    fn set_handles(&mut self, handles: Vec<Hsb>) {
        self.handles = handles;
        self.touched = true;
    }

    /// Moves the first handle to `swatch` and turns the others with it, keeping their spacing. A
    /// gray swatch makes every handle that gray. Turns the tint back on when it was off.
    pub fn recolor(&mut self, swatch: Hsb) {
        let Some(first) = self.handles.first().copied() else { return };
        if self.intensity == 0 {
            self.intensity = 50;
        }
        let mut handles: Vec<Hsb> = self
            .handles
            .iter()
            .map(|h| {
                if swatch.saturation < 0.05 {
                    Hsb::new(h.hue, 0., swatch.brightness)
                } else {
                    Hsb::new(
                        (swatch.hue + h.hue - first.hue + 1.).rem_euclid(1.),
                        (swatch.saturation + h.saturation - first.saturation).clamp(0.15, 1.),
                        swatch.brightness,
                    )
                }
            })
            .collect();
        handles[0] = swatch;
        self.set_handles(handles);
    }

    /// The empty ring: no tint.
    pub fn no_color(&mut self) {
        self.intensity = 0;
    }

    /// A matching color after the last (at most three), selected.
    pub fn add(&mut self) {
        let Some(last) = self.handles.last().copied() else { return };
        if self.handles.len() >= 3 {
            return;
        }
        let mut handles = self.handles.clone();
        handles.push(Hsb::new((last.hue + 0.18).rem_euclid(1.), last.saturation.max(0.35), last.brightness));
        self.selected = handles.len() - 1;
        self.set_handles(handles);
    }

    /// Removes the selected color; the last one stays.
    pub fn remove(&mut self) {
        if self.handles.len() <= 1 {
            return;
        }
        let mut handles = self.handles.clone();
        let at = if self.selected < handles.len() { self.selected } else { handles.len() - 1 };
        handles.remove(at);
        self.selected = self.selected.min(handles.len() - 1);
        self.set_handles(handles);
    }

    /// Handle `index` dragged to `hue` and `saturation`: the first turns the whole set by the
    /// same hue and saturation, the others move alone.
    pub fn drag(&mut self, index: usize, hue: f64, saturation: f64) {
        if index >= self.handles.len() {
            return;
        }
        let handles = if index == 0 {
            let old = self.handles[0];
            let (turn, reach) = (hue - old.hue, saturation - old.saturation);
            self.handles
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    if i == 0 {
                        Hsb::new(hue, saturation, h.brightness)
                    } else {
                        Hsb::new((h.hue + turn + 1.).rem_euclid(1.), (h.saturation + reach).clamp(0., 1.), h.brightness)
                    }
                })
                .collect()
        } else {
            let mut handles = self.handles.clone();
            handles[index].hue = hue;
            handles[index].saturation = saturation;
            handles
        };
        self.set_handles(handles);
    }
}

/// The field's hue and saturation at `p`: the angle around `center` (counterclockwise from the
/// right) and the distance from it, a full color at `radius`.
pub fn hue_saturation_at(p: (f64, f64), center: (f64, f64), radius: f64) -> (f64, f64) {
    let (dx, dy) = (p.0 - center.0, center.1 - p.1);
    let hue = (dy.atan2(dx) / (2. * PI)).rem_euclid(1.);
    (hue, (dx.hypot(dy) / radius).min(1.))
}

/// Where a handle of `hue` and `saturation` sits in the field.
pub fn point_of(h: Hsb, center: (f64, f64), radius: f64) -> (f64, f64) {
    let angle = h.hue * 2. * PI;
    let distance = h.saturation * radius;
    (center.0 + angle.cos() * distance, center.1 - angle.sin() * distance)
}

/// The handle under `p` (within 28 points), the nearest when several are.
pub fn nearest_handle(handles: &[Hsb], p: (f64, f64), center: (f64, f64), radius: f64) -> Option<usize> {
    handles
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let spot = point_of(*h, center, radius);
            (i, (spot.0 - p.0).hypot(spot.1 - p.1))
        })
        .filter(|(_, d)| *d < 28.)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The dial's value for a point at `dx` right of and `dy` above its center: straight up is the
/// middle, 150 degrees either way the ends.
pub fn dial_value(dx: f64, dy: f64) -> f64 {
    let degrees = dx.atan2(dy).to_degrees();
    (degrees.clamp(-SWEEP, SWEEP) / SWEEP + 1.) / 2.
}

const SWEEP: f64 = 150.;
const WIDTH: f32 = 340.;
const PAD: f32 = 14.;
const FIELD_H: f32 = 230.;
const THUMB_W: f32 = 22.;
const DIAL: f32 = 76.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    Handle(usize),
    Intensity,
    Grain,
}

pub struct ThemeEditor {
    ui: Entity<Ui>,
    pub project: Uuid,
    pub draft: ThemeDraft,
    pub page: usize,
    dragging: Option<Drag>,
    field: Rc<Cell<Option<Bounds<Pixels>>>>,
    slider: Rc<Cell<Option<Bounds<Pixels>>>>,
    dial: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl ThemeEditor {
    pub fn new(ui: Entity<Ui>, project: Uuid, cx: &mut Context<Self>) -> Self {
        let draft = {
            let ui = ui.read(cx);
            let p = ui.store.shown().and_then(|s| s.projects.get(&project));
            match p {
                Some(p) => ThemeDraft::of(p, &ui.theme_of(p)),
                None => ThemeDraft::of(&placeholder(project), &Theme::default()),
            }
        };
        // The page with the first color on it.
        let first = draft.handles.first().map(Hsb::hex).unwrap_or_default();
        let page = SWATCHES.iter().position(|p| p.contains(&first.as_str())).unwrap_or(0);
        Self {
            ui,
            project,
            draft,
            page,
            dragging: None,
            field: Rc::default(),
            slider: Rc::default(),
            dial: Rc::default(),
        }
    }

    /// Changes the draft and shows it on the window.
    fn edit(&mut self, f: impl FnOnce(&mut ThemeDraft), cx: &mut Context<Self>) {
        let before = self.draft.clone();
        f(&mut self.draft);
        if self.draft != before {
            let (id, theme) = (self.project, self.draft.theme());
            self.ui.update(cx, |ui, cx| {
                ui.theme_preview = Some((id, theme));
                cx.notify();
            });
        }
        cx.notify();
    }

    fn field_geometry(&self) -> Option<(Bounds<Pixels>, (f64, f64), f64)> {
        let b = self.field.get()?;
        let (w, h) = (f64::from(b.size.width), f64::from(b.size.height));
        Some((b, (w / 2., h / 2.), w.min(h) / 2. - 18.))
    }

    fn press(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((b, center, radius)) = self.field_geometry() else { return };
        let p = (f64::from(at.x - b.origin.x), f64::from(at.y - b.origin.y));
        let index = nearest_handle(&self.draft.handles, p, center, radius).unwrap_or(self.draft.selected);
        self.draft.selected = index;
        self.dragging = Some(Drag::Handle(index));
        self.move_to(at, cx);
    }

    fn move_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        match self.dragging {
            Some(Drag::Handle(index)) => {
                let Some((b, center, radius)) = self.field_geometry() else { return };
                let p = (f64::from(at.x - b.origin.x), f64::from(at.y - b.origin.y));
                let (hue, saturation) = hue_saturation_at(p, center, radius);
                self.edit(|d| d.drag(index, hue, saturation), cx);
            }
            Some(Drag::Intensity) => {
                let Some(b) = self.slider.get() else { return };
                let travel = (f32::from(b.size.width) - THUMB_W).max(1.);
                let value = ((f32::from(at.x - b.origin.x) - THUMB_W / 2.) / travel).clamp(0., 1.);
                self.edit(|d| d.intensity = (value * 100.).round() as i64, cx);
            }
            Some(Drag::Grain) => {
                let Some(b) = self.dial.get() else { return };
                let c = b.center();
                let value = dial_value(f64::from(at.x - c.x), f64::from(c.y - at.y));
                self.edit(|d| d.grain = (value * 100.).round() as i64, cx);
            }
            None => {}
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.dragging = None;
        cx.notify();
    }

    fn mode_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            (ThemeMode::Auto, "theme-mode-auto", icons::ui::AUTO),
            (ThemeMode::Light, "theme-mode-light", icons::ui::LIGHT),
            (ThemeMode::Dark, "theme-mode-dark", icons::ui::DARK),
        ];
        div().flex().gap(px(14.)).children(modes.into_iter().map(|(mode, id, icon)| {
            let on = self.draft.mode == mode;
            div()
                .id(id)
                .test_support()
                .size(px(34.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_2()
                .border_color(if on { style::accent() } else { gpui_kit::transparent_black() })
                .child(svg().path(icon).size(px(15.)).text_color(if on { style::ink() } else { style::mute() }))
                .on_click(cx.listener(move |this, _, _, cx| this.edit(|d| d.mode = mode, cx)))
        }))
    }

    fn color_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = self.field.clone();
        let dragging = self.dragging.is_some();
        let this = cx.entity().downgrade();
        // The dots, each the color under it, faintly; while something is dragged, the pointer is
        // followed anywhere in the window, as the Mac app's drag does.
        let dots = canvas(
            move |b, _, _| bounds.set(Some(b)),
            move |b, _, window, _| {
                let (w, h) = (f64::from(b.size.width), f64::from(b.size.height));
                let (center, radius) = ((w / 2., h / 2.), w.min(h) / 2. - 18.);
                let step = 11.;
                let mut y = step / 2.;
                while y < h {
                    let mut x = step / 2.;
                    while x < w {
                        let (hue, saturation) = hue_saturation_at((x, y), center, radius);
                        let c = Hsb::new(hue, saturation, 0.9).color().opacity(0.55);
                        let at = point(b.origin.x + px(x as f32 - 1.), b.origin.y + px(y as f32 - 1.));
                        window.paint_quad(fill(Bounds::new(at, size(px(2.), px(2.))), c).corner_radii(px(1.)));
                        x += step;
                    }
                    y += step;
                }
                if dragging {
                    let moved = this.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx: &mut App| {
                        if phase == DispatchPhase::Bubble {
                            moved
                                .update(cx, |e, cx| match ev.pressed_button {
                                    Some(MouseButton::Left) => e.move_to(ev.position, cx),
                                    _ => e.release(cx),
                                })
                                .ok();
                        }
                    });
                    let released = this.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx: &mut App| {
                        if phase == DispatchPhase::Bubble {
                            released.update(cx, |e, cx| e.release(cx)).ok();
                        }
                    });
                }
            },
        )
        .absolute()
        .inset_0();
        let (center, radius) = ((f64::from(WIDTH - 2. * PAD) / 2., f64::from(FIELD_H) / 2.), {
            let (w, h) = (f64::from(WIDTH - 2. * PAD), f64::from(FIELD_H));
            w.min(h) / 2. - 18.
        });
        let handles = self.draft.handles.iter().enumerate().map(|(i, h)| {
            let d = if i == 0 { 42. } else { 30. };
            let (x, y) = point_of(*h, center, radius);
            div()
                .id(ElementId::Name(format!("theme-handle-{i}").into()))
                .test_support()
                .absolute()
                .left(px(x as f32 - d / 2.))
                .top(px(y as f32 - d / 2.))
                .size(px(d))
                .rounded_full()
                .bg(h.color())
                .border(px(if i == self.draft.selected { 5. } else { 3. }))
                .border_color(style::hex(0xffffff))
                .when(i == self.draft.selected, |d| d.shadow_md())
                .when(i != self.draft.selected, |d| d.shadow_sm())
        });
        div()
            .id("theme-field")
            .test_support()
            .relative()
            .w(px(WIDTH - 2. * PAD))
            .h(px(FIELD_H))
            .child(dots)
            .children(handles)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| this.press(ev.position, cx)),
            )
    }

    fn add_remove(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.draft.handles.len();
        let button = |id: &'static str, icon: &'static str, enabled: bool| -> Clickable {
            div()
                .id(id)
                .test_support()
                .size(px(24.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path(icon).size(px(14.)).text_color(style::mute()))
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(style::hover())))
                .when(!enabled, |d| d.opacity(0.35))
        };
        div()
            .flex()
            .gap(px(36.))
            .child(button("theme-remove", icons::ui::MINUS, n > 1).on_click(cx.listener(|this, _, _, cx| {
                this.edit(ThemeDraft::remove, cx);
            })))
            .child(button("theme-add", icons::ui::PLUS, n < 3).on_click(cx.listener(|this, _, _, cx| {
                this.edit(ThemeDraft::add, cx);
            })))
    }

    fn swatches(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page;
        let off = self.draft.intensity == 0;
        let current = if off { None } else { self.draft.handles.first().map(Hsb::hex) };
        let ring = |id: String, on: bool| {
            div()
                .id(ElementId::Name(id.into()))
                .test_support()
                .flex_none()
                .size(px(30.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border_2()
                .border_color(if on { style::ink().opacity(0.8) } else { gpui_kit::transparent_black() })
        };
        let arrow = |id: &'static str, icon: &'static str, enabled: bool| {
            div()
                .id(id)
                .test_support()
                .flex_none()
                .w(px(16.))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path(icon).size(px(13.)).text_color(style::mute()))
                .when(enabled, |d| d.cursor_pointer())
                .when(!enabled, |d| d.opacity(0.35))
        };
        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(2.))
            .child(arrow("theme-page-previous", icons::ui::PREVIOUS, page > 0).on_click(cx.listener(
                |this, _, _, cx| {
                    this.page = this.page.saturating_sub(1);
                    cx.notify();
                },
            )))
            .when(page == NEUTRAL, |d| {
                d.child(
                    ring("theme-no-color".into(), off)
                        .child(
                            div()
                                .size(px(24.))
                                .rounded_full()
                                .border(px(1.5))
                                .border_dashed()
                                .border_color(style::mute()),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.edit(ThemeDraft::no_color, cx))),
                )
            })
            .children(SWATCHES[page].iter().map(|&hex| {
                let swatch = Hsb::from_hex(hex).unwrap_or(Hsb::new(0., 0., 0.5));
                let on = current.as_deref() == Some(hex);
                ring(format!("theme-swatch-{}", &hex[1..]), on)
                    .child(
                        div()
                            .size(px(24.))
                            .rounded_full()
                            .bg(swatch.color())
                            .border_1()
                            .border_color(style::ink().opacity(0.15)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.edit(|d| d.recolor(swatch), cx)))
            }))
            .child(arrow("theme-page-next", icons::ui::NEXT, page + 1 < SWATCHES.len()).on_click(cx.listener(
                |this, _, _, cx| {
                    this.page = (this.page + 1).min(SWATCHES.len() - 1);
                    cx.notify();
                },
            )));
        let dots = div().flex().justify_center().gap(px(5.)).children((0..SWATCHES.len()).map(|i| {
            div()
                .id(ElementId::Name(format!("theme-page-{}", PAGE_NAMES[i].to_lowercase()).into()))
                .test_support()
                .size(px(5.))
                .rounded_full()
                .bg(if i == page { style::ink().opacity(0.6) } else { style::mute().opacity(0.3) })
        }));
        div().flex().flex_col().gap(px(6.)).child(row).child(dots)
    }

    /// How strongly the theme tints, drawn as a wave that grows with it: bright left of the thumb.
    fn wave_slider(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.draft.intensity as f32 / 100.;
        let bounds = self.slider.clone();
        let wave = canvas(
            move |b, _, _| bounds.set(Some(b)),
            move |b, _, window, _| {
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let mid = h / 2.;
                let amplitude = 11. * value;
                let thumb = (w - THUMB_W) * value + THUMB_W / 2.;
                let (start, end) = (12., w - 12.);
                let mut x = start;
                while x <= end {
                    let y = mid + ((x - start) / 26. * 2. * std::f32::consts::PI).sin() * amplitude;
                    let c = if x <= thumb { style::ink().opacity(0.65) } else { style::mute().opacity(0.35) };
                    let at = point(b.origin.x + px(x - 1.75), b.origin.y + px(y - 1.75));
                    window.paint_quad(fill(Bounds::new(at, size(px(3.5), px(3.5))), c).corner_radii(px(1.75)));
                    x += 1.;
                }
            },
        )
        .absolute()
        .inset_0();
        let travel_left = move |w: f32| (w - THUMB_W) * value;
        let width = self.slider.get().map_or(180., |b| f32::from(b.size.width));
        div()
            .id("theme-intensity")
            .test_support()
            .relative()
            .flex_1()
            .h(px(56.))
            .cursor_pointer()
            .child(div().absolute().left_0().right_0().top(px(13.)).h(px(30.)).rounded_full().bg(style::hover()))
            .child(wave)
            .child(
                div()
                    .id("theme-intensity-thumb")
                    .test_support()
                    .absolute()
                    .top(px(3.))
                    .left(px(travel_left(width)))
                    .w(px(THUMB_W))
                    .h(px(50.))
                    .rounded_full()
                    .bg(style::hex(0xffffff))
                    .shadow_md(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.dragging = Some(Drag::Intensity);
                    this.move_to(ev.position, cx);
                }),
            )
    }

    /// Grain: a knob ringed with dots, lit up to its pointer.
    fn grain_dial(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.draft.grain as f64 / 100.;
        let angle = (value * 2. - 1.) * SWEEP;
        let bounds = self.dial.clone();
        let ring = canvas(
            move |b, _, _| bounds.set(Some(b)),
            move |b, _, window, _| {
                let c = b.center();
                for i in 0..24 {
                    let dot = i as f64 / 24. * 360. - 180.;
                    let lit = dot >= -SWEEP && dot <= angle;
                    let r = f64::from(DIAL) / 2. - 3.;
                    let (x, y) = (dot.to_radians().sin() * r, -dot.to_radians().cos() * r);
                    let color = if lit { style::ink().opacity(0.7) } else { style::mute().opacity(0.3) };
                    let at = point(c.x + px(x as f32 - 2.), c.y + px(y as f32 - 2.));
                    window.paint_quad(fill(Bounds::new(at, size(px(4.), px(4.))), color).corner_radii(px(2.)));
                }
            },
        )
        .absolute()
        .inset_0();
        let knob = f64::from(DIAL) / 2. - 12.;
        let (kx, ky) = (angle.to_radians().sin() * knob, -angle.to_radians().cos() * knob);
        let inner = DIAL * 0.56;
        div()
            .id("theme-grain")
            .test_support()
            .relative()
            .flex_none()
            .size(px(DIAL))
            .cursor_pointer()
            .child(ring)
            .child(
                div()
                    .absolute()
                    .left(px((DIAL - inner) / 2.))
                    .top(px((DIAL - inner) / 2.))
                    .size(px(inner))
                    .rounded_full()
                    .border_1()
                    .border_color(style::mute().opacity(0.5)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(DIAL / 2. + kx as f32 - 4.5))
                    .top(px(DIAL / 2. + ky as f32 - 4.5))
                    .size(px(9.))
                    .rounded_full()
                    .bg(style::hex(0xffffff))
                    .shadow_sm(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.dragging = Some(Drag::Grain);
                    this.move_to(ev.position, cx);
                }),
            )
    }
}

/// A stand-in for a project that went away while the editor opened.
fn placeholder(id: Uuid) -> ProjectRecord {
    ProjectRecord {
        id,
        key: String::new(),
        name: String::new(),
        notes: String::new(),
        icon: String::new(),
        color: "gray".into(),
        theme: Theme::default(),
        visibility: ob_shared::model::Visibility::Private,
        position: String::new(),
        created_at: chrono::DateTime::UNIX_EPOCH,
        archived_at: None,
    }
}

impl Render for ThemeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Light or Dark turns the editor too; Auto follows the app.
        let dark = match self.draft.mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::Auto => style::is_dark(),
        };
        style::with_dark(dark, || {
            div()
                .id("theme-editor")
                .test_support()
                .occlude()
                .w(px(WIDTH))
                .p(px(PAD))
                .flex()
                .flex_col()
                .gap(px(14.))
                .rounded(px(14.))
                .bg(style::bg())
                .border_1()
                .border_color(style::line())
                .shadow_lg()
                .text_color(style::ink())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .rounded(px(14.))
                        .bg(style::hover())
                        .child(div().pt(px(12.)).child(self.mode_picker(cx)))
                        .child(self.color_field(cx))
                        .child(div().pb(px(10.)).child(self.add_remove(cx))),
                )
                .child(self.swatches(cx))
                .child(div().flex().items_center().gap(px(18.)).child(self.wave_slider(cx)).child(self.grain_dial(cx)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ob_client::fixtures::{WEB, project};
    use ob_shared::model::Visibility;

    fn draft(colors: &[&str]) -> ThemeDraft {
        let (_, p) = project(WEB, "WEB", "Website", Visibility::Open, "a");
        let theme = Theme { colors: colors.iter().map(|c| c.to_string()).collect(), ..Theme::default() };
        ThemeDraft::of(&p, &theme)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_color_reads_and_writes_as_rrggbb_through_hue_saturation_and_brightness() {
        for hex in ["#E5484D", "#0090FF", "#FFFFFF", "#000000", "#46A758", "#9C9C9C"] {
            assert_eq!(Hsb::from_hex(hex).unwrap().hex(), hex);
        }
        let red = Hsb::from_hex("#FF0000").unwrap();
        assert!(close(red.hue, 0.) && close(red.saturation, 1.) && close(red.brightness, 1.));
        let blue = Hsb::from_hex("#0000FF").unwrap();
        assert!(close(blue.hue, 2. / 3.));
        assert_eq!(Hsb::from_hex("#12345"), None);
        assert_eq!(Hsb::from_hex("red"), None);
    }

    #[test]
    fn the_editor_starts_from_the_theme_colors_or_the_project_color_and_saves_them_only_once_moved() {
        let d = draft(&["#E5484D", "#0090FF"]);
        assert_eq!(d.handles.len(), 2);
        assert_eq!(d.theme().colors, vec!["#E5484D", "#0090FF"]);
        // No theme colors: one handle in the project color, and the theme keeps no colors until a
        // handle moves (the glyph keeps following the project color).
        let mut plain = draft(&[]);
        assert_eq!(plain.handles.len(), 1);
        assert_eq!(plain.theme().colors, Vec::<String>::new());
        plain.mode = ThemeMode::Dark;
        assert_eq!(plain.theme().colors, Vec::<String>::new(), "the mode isn't a color");
        plain.add();
        assert_eq!(plain.theme().colors.len(), 2);
    }

    #[test]
    fn a_swatch_recolors_every_handle_and_keeps_their_spacing_and_the_ring_turns_the_tint_off() {
        let mut d = draft(&["#FF0000", "#00FF00"]);
        let spacing = d.handles[1].hue - d.handles[0].hue;
        let swatch = Hsb::from_hex("#0090FF").unwrap();
        d.recolor(swatch);
        assert_eq!(d.handles[0].hex(), "#0090FF");
        assert!(close((d.handles[1].hue - d.handles[0].hue).rem_euclid(1.), spacing.rem_euclid(1.)));
        // Gray makes every handle that gray.
        d.recolor(Hsb::from_hex("#9C9C9C").unwrap());
        assert!(d.handles.iter().all(|h| h.hex() == "#9C9C9C"));
        d.no_color();
        assert_eq!(d.theme().intensity, 0);
        d.recolor(swatch);
        assert_eq!(d.theme().intensity, 50, "a swatch turns the tint back on");
    }

    #[test]
    fn plus_adds_a_matching_color_up_to_three_and_minus_removes_the_selected_one() {
        let mut d = draft(&["#FF0000"]);
        d.add();
        assert_eq!(d.handles.len(), 2);
        assert_eq!(d.selected, 1);
        assert!(close(d.handles[1].hue, 0.18));
        d.add();
        d.add();
        assert_eq!(d.handles.len(), 3, "at most three");
        d.selected = 0;
        d.remove();
        assert_eq!(d.handles.len(), 2);
        assert!(close(d.handles[0].hue, 0.18), "the selected one went");
        d.remove();
        d.remove();
        assert_eq!(d.handles.len(), 1, "the last stays");
    }

    #[test]
    fn the_big_handle_turns_the_whole_set_and_a_small_one_moves_alone() {
        let mut d = draft(&["#FF0000", "#00FF00"]);
        let second = d.handles[1];
        d.drag(0, 0.25, 0.5);
        assert!(close(d.handles[0].hue, 0.25) && close(d.handles[0].saturation, 0.5));
        assert!(close(d.handles[1].hue, (second.hue + 0.25).rem_euclid(1.)));
        assert!(close(d.handles[1].saturation, 0.5));
        let first = d.handles[0];
        d.drag(1, 0.9, 0.2);
        assert_eq!(d.handles[0], first);
        assert!(close(d.handles[1].hue, 0.9) && close(d.handles[1].saturation, 0.2));
    }

    #[test]
    fn the_field_maps_angle_to_hue_and_distance_to_saturation() {
        let (center, radius) = ((100., 100.), 80.);
        let (hue, sat) = hue_saturation_at((180., 100.), center, radius);
        assert!(close(hue, 0.) && close(sat, 1.), "right: red, full");
        let (hue, sat) = hue_saturation_at((100., 60.), center, radius);
        assert!(close(hue, 0.25) && close(sat, 0.5), "up: a quarter turn, half way");
        let (_, sat) = hue_saturation_at((400., 100.), center, radius);
        assert!(close(sat, 1.), "past the edge is full");
        let h = Hsb::new(0.25, 0.5, 1.);
        let p = point_of(h, center, radius);
        assert!(close(p.0, 100.) && close(p.1, 60.));
        assert_eq!(nearest_handle(&[h], (105., 62.), center, radius), Some(0));
        assert_eq!(nearest_handle(&[h], (150., 150.), center, radius), None);
    }

    #[test]
    fn the_dial_runs_from_150_degrees_left_to_150_right_of_straight_up() {
        assert!(close(dial_value(0., 1.), 0.5));
        assert!(close(dial_value(-0.0001, -1.), 0.), "past the left end is none");
        assert!(close(dial_value(-1., 0.), 0.5 - 90. / 300.));
        assert!(close(dial_value(1., 0.), 0.5 + 90. / 300.));
    }
}
