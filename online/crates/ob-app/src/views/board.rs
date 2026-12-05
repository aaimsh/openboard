//! The Kanban board's drag and drop: dragging a card picks "before or after" the card under the
//! pointer, and dropping asks for a move by anchors, never by index (design rule 4).
use gpui_kit::{
    AppContext, Context, DragMoveEvent, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, TestSupportExt as _, Window, div, px,
};

use crate::text::label;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRequest {
    pub card: String,
    pub lane: String,
    /// The card it lands after, or `None` for the top of the lane.
    pub after: Option<String>,
    /// The card it lands before, or `None` for the bottom.
    pub before: Option<String>,
}

pub struct Lane {
    pub id: String,
    pub title: String,
    pub cards: Vec<(String, String)>,
}

pub struct Board {
    pub lanes: Vec<Lane>,
    pub moves: Vec<MoveRequest>,
    hint: Option<(String, Option<String>, Option<String>)>,
}

#[derive(Clone)]
pub struct DraggedCard {
    pub id: String,
    pub title: String,
}

struct DragPreview(String);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(220.)).p_2().bg(gpui_kit::white()).border_1().rounded(px(6.)).child(label(self.0.clone()))
    }
}

impl Board {
    pub fn new(lanes: Vec<Lane>) -> Self {
        Self { lanes, moves: Vec::new(), hint: None }
    }

    /// The anchors for dropping `dragged` before or after `target` in `lane`.
    fn anchors(&self, lane: &str, dragged: &str, target: &str, after_target: bool) -> (Option<String>, Option<String>) {
        let cards: Vec<&String> = self
            .lanes
            .iter()
            .find(|l| l.id == lane)
            .map(|l| l.cards.iter().map(|c| &c.0).filter(|c| *c != dragged).collect())
            .unwrap_or_default();
        let Some(i) = cards.iter().position(|c| *c == target) else { return (None, None) };
        if after_target {
            (Some(cards[i].clone()), cards.get(i + 1).map(|c| (*c).clone()))
        } else {
            (i.checked_sub(1).map(|j| cards[j].clone()), Some(cards[i].clone()))
        }
    }

    fn drop_on(&mut self, lane: &str, dragged: &DraggedCard) {
        let (after, before) = match &self.hint {
            Some((l, after, before)) if l == lane => (after.clone(), before.clone()),
            // Dropped on the lane's empty space: the bottom.
            _ => {
                let last = self
                    .lanes
                    .iter()
                    .find(|l| l.id == lane)
                    .and_then(|l| l.cards.iter().rev().find(|c| c.0 != dragged.id))
                    .map(|c| c.0.clone());
                (last, None)
            }
        };
        self.hint = None;
        self.moves.push(MoveRequest { card: dragged.id.clone(), lane: lane.to_string(), after, before });
    }
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this: Entity<Board> = cx.entity();
        div().size_full().flex().gap_3().p_3().children(self.lanes.iter().map(|lane| {
            let lane_id = lane.id.clone();
            let drop_board = this.clone();
            div()
                .id(gpui_kit::ElementId::Name(format!("lane-{}", lane.id).into()))
                .test_support()
                .w(px(240.))
                .min_h(px(400.))
                .flex()
                .flex_col()
                .gap_2()
                .child(label(lane.title.clone()))
                .on_drop(move |dragged: &DraggedCard, _, cx| {
                    let lane = lane_id.clone();
                    drop_board.update(cx, |b, cx| {
                        b.drop_on(&lane, dragged);
                        cx.notify();
                    });
                })
                .children(lane.cards.iter().map(|(id, title)| {
                    let board = this.clone();
                    let (lane, target) = (lane.id.clone(), id.clone());
                    div()
                        .id(gpui_kit::ElementId::Name(format!("card-{id}").into()))
                        .test_support()
                        .p_2()
                        .h(px(48.))
                        .border_1()
                        .rounded(px(6.))
                        .child(label(title.clone()))
                        .on_drag(DraggedCard { id: id.clone(), title: title.clone() }, |d, _, _, cx| {
                            cx.new(|_| DragPreview(d.title.clone()))
                        })
                        .on_drag_move(move |e: &DragMoveEvent<DraggedCard>, _, cx| {
                            if !e.bounds.contains(&e.event.position) {
                                return;
                            }
                            let dragged = e.drag(cx).id.clone();
                            let after_target = e.event.position.y >= e.bounds.center().y;
                            board.update(cx, |b, _| {
                                if dragged == target {
                                    return;
                                }
                                let (after, before) = b.anchors(&lane, &dragged, &target, after_target);
                                b.hint = Some((lane.clone(), after, before));
                            });
                        })
                }))
        }))
    }
}
