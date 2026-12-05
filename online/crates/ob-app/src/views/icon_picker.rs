//! A project's icon, picked as in the Mac app: Emoji or Icon, with a trash button that clears it.
//! Emoji has a search field, a scrolling grid and a bar of categories that jumps between them; Icon
//! is a grid of the Mac app's symbols. Every pick is sent at once (`Picked`); the owner decides
//! what it does (Project Settings keeps it until Save, Change Icon saves it).
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AppContext, Context, ElementId, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollStrategy, StatefulInteractiveElement, Styled, UniformListScrollHandle, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    px, svg, uniform_list,
};
use ob_shared::rules::icon::is_emoji;

use super::style::{self, Clickable};
use crate::icons::{self, EMOJI_CATEGORIES, PICKER};
use crate::text::{field, label};

/// Picks in a row, as in the Mac app's grid.
pub const COLUMNS: usize = 8;
const CELL: f32 = 30.;
const GAP: f32 = 2.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerTab {
    Emoji,
    Icon,
}

/// The icon picked: nothing (the trash button), an emoji or a symbol name.
pub struct Picked(pub String);

pub struct IconPicker {
    pub tab: PickerTab,
    /// The icon picked now, shown selected.
    pub icon: String,
    pub query: Entity<InputState>,
    rows: UniformListScrollHandle,
}

impl EventEmitter<Picked> for IconPicker {}

impl IconPicker {
    pub fn new(icon: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        // Typing a search starts the grid from its top.
        cx.subscribe_in(&query, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.rows.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        })
        .detach();
        let tab = if is_emoji(&icon) { PickerTab::Emoji } else { PickerTab::Icon };
        Self { tab, icon, query, rows: UniformListScrollHandle::new() }
    }

    pub fn pick(&mut self, icon: String, cx: &mut Context<Self>) {
        self.icon = icon.clone();
        cx.emit(Picked(icon));
        cx.notify();
    }

    /// Shows Emoji or Icon. Emoji takes the keys, for its search.
    pub fn show(&mut self, tab: PickerTab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == PickerTab::Emoji {
            self.query.update(cx, |q, cx| q.focus(window, cx));
        }
        cx.notify();
    }

    /// Clears the search and scrolls to a category's first emoji.
    fn jump(&mut self, category: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |q, cx| q.set_value("", window, cx));
        if let Some(first) = icons::emoji().iter().position(|e| e.category == category) {
            self.rows.scroll_to_item(first / COLUMNS, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// The emoji the grid shows: all of them, or those whose name has every word searched.
    fn emoji_shown(&self, cx: &gpui_kit::App) -> Vec<&'static str> {
        let query = self.query.read(cx).value();
        if query.trim().is_empty() {
            icons::emoji().iter().map(|e| e.emoji).collect()
        } else {
            icons::search_emoji(&query).into_iter().map(|e| e.emoji).collect()
        }
    }

    fn grid(&self, id: &'static str, items: Rc<Vec<&'static str>>, emoji: bool, cx: &mut Context<Self>) -> AnyGrid {
        let rows = items.len().div_ceil(COLUMNS);
        let selected = self.icon.clone();
        uniform_list(
            id,
            rows,
            cx.processor(move |_, range: Range<usize>, _, cx| {
                range
                    .map(|row| {
                        let start = row * COLUMNS;
                        let end = (start + COLUMNS).min(items.len());
                        div().flex().gap(px(GAP)).pb(px(GAP)).children(items[start..end].iter().map(|&item| {
                            let on = item == selected;
                            let cell = cell(if emoji { format!("emoji-{item}") } else { format!("icon-{item}") }, on);
                            let cell = if emoji {
                                cell.text_size(px(20.)).child(label(item))
                            } else {
                                // Unknown names can't be in the picker: every picker icon has a drawing.
                                let path = icons::drawing(item).unwrap_or(icons::ui::OPEN);
                                cell.child(svg().path(path).size(px(16.)).text_color(style::ink()))
                            };
                            cell.on_click(cx.listener(move |this, _, _, cx| this.pick(item.to_string(), cx)))
                        }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.rows)
        .size_full()
    }
}

type AnyGrid = gpui_kit::UniformList;

/// A pick's square: the selected one shaded, the others shaded under the pointer.
fn cell(id: String, on: bool) -> Clickable {
    div()
        .id(ElementId::Name(id.into()))
        .test_support()
        .flex_none()
        .size(px(CELL))
        .rounded(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(on, |d| d.bg(style::ink().opacity(0.18)))
        .when(!on, |d| d.hover(|s| s.bg(style::ink().opacity(0.09))))
}

/// One of Emoji and Icon.
fn segment(id: &'static str, text: &'static str, on: bool) -> Clickable {
    div()
        .id(id)
        .test_support()
        .flex_1()
        .h(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .cursor_pointer()
        .when(on, |d| d.bg(style::bg()).shadow_sm().font_weight(gpui_kit::FontWeight::MEDIUM))
        .when(!on, |d| d.text_color(style::mute()))
        .child(text)
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = div()
            .flex()
            .w(px(150.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(style::hover())
            .child(
                segment("icon-tab-emoji", "Emoji", self.tab == PickerTab::Emoji)
                    .on_click(cx.listener(|this, _, window, cx| this.show(PickerTab::Emoji, window, cx))),
            )
            .child(
                segment("icon-tab-icon", "Icon", self.tab == PickerTab::Icon)
                    .on_click(cx.listener(|this, _, window, cx| this.show(PickerTab::Icon, window, cx))),
            );
        let trash = div()
            .id("icon-remove")
            .test_support()
            .flex_none()
            .size(px(26.))
            .rounded_full()
            .border_1()
            .border_color(style::line())
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(style::hover()))
            .child(svg().path(icons::ui::TRASH).size(px(13.)).text_color(style::mute()))
            .on_click(cx.listener(|this, _, _, cx| this.pick(String::new(), cx)));
        let body = match self.tab {
            PickerTab::Icon => self.grid("icon-rows", Rc::new(PICKER.to_vec()), false, cx).into_any_element(),
            PickerTab::Emoji => {
                let shown = self.emoji_shown(cx);
                let empty = shown.is_empty();
                let search = div().id("icon-search").test_support().child(
                    field(&self.query).prefix(svg().path(icons::ui::SEARCH).size(px(13.)).text_color(style::mute())),
                );
                let categories = div().flex().pt(px(6.)).border_t_1().border_color(style::line()).children(
                    EMOJI_CATEGORIES.iter().enumerate().map(|(c, category)| {
                        div()
                            .id(ElementId::Name(format!("emoji-cat-{}", category.id).into()))
                            .test_support()
                            .flex_1()
                            .h(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .rounded(px(5.))
                            .hover(|s| s.bg(style::hover()))
                            .child(svg().path(category.icon).size(px(14.)).text_color(style::mute()))
                            .on_click(cx.listener(move |this, _, window, cx| this.jump(c, window, cx)))
                    }),
                );
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(search)
                    .child(div().flex_1().min_h(px(0.)).map(|d| {
                        if empty {
                            d.pt_4().flex().justify_center().child(style::note("No emoji match."))
                        } else {
                            d.child(self.grid("emoji-rows", Rc::new(shown), true, cx))
                        }
                    }))
                    .child(categories)
                    .into_any_element()
            }
        };
        div()
            .id("icon-picker")
            .test_support()
            .w(px(280.))
            .h(px(330.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .text_color(style::ink())
            .child(div().flex().items_center().justify_center().gap_2().child(tabs).child(trash))
            .child(div().flex_1().min_h(px(0.)).flex().justify_center().child(body))
    }
}
