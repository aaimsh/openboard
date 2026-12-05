//! Dragging a row of a list to a new place (a project's pins on Pinned, the projects in Manage
//! Projects): where a row dropped on another lands, as the anchors its move sends.
use gpui_kit::{
    AnyElement, App, AppContext as _, DragMoveEvent, Entity, InteractiveElement as _, IntoElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _, px,
};
use uuid::Uuid;

use super::project::DragPreview;
use super::shell::Shell;
use super::style;

/// A list whose rows can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// A project's pins, on Pinned.
    Pins(Uuid),
    /// The active projects, in Manage Projects.
    Projects,
}

/// A row being dragged.
#[derive(Clone, Debug)]
pub struct DraggedRow {
    pub list: List,
    pub id: Uuid,
    pub title: String,
}

/// Where the row being dragged would land: in `list`, after and before these rows, or nowhere
/// new (`None`, over itself or its own place).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    pub list: List,
    pub anchors: Option<(Option<Uuid>, Option<Uuid>)>,
}

/// Where `dragged` lands when dropped on the upper or lower half of `target`, among `ids` in their
/// order: the rows it goes after and before, or `None` when it would stay where it is.
pub fn drop_anchors(ids: &[Uuid], dragged: Uuid, target: Uuid, below: bool) -> Option<(Option<Uuid>, Option<Uuid>)> {
    let from = ids.iter().position(|x| *x == dragged)?;
    if target == dragged {
        return None;
    }
    let others: Vec<Uuid> = ids.iter().copied().filter(|x| *x != dragged).collect();
    let i = others.iter().position(|x| *x == target)?;
    let anchors = if below {
        (Some(others[i]), others.get(i + 1).copied())
    } else {
        (i.checked_sub(1).map(|j| others[j]), Some(others[i]))
    };
    let now = (from.checked_sub(1).map(|j| ids[j]), ids.get(from + 1).copied());
    (anchors != now).then_some(anchors)
}

/// The preview that follows the pointer.
pub fn preview(
    row: &DraggedRow,
    _: gpui_kit::Point<gpui_kit::Pixels>,
    _: &mut Window,
    cx: &mut App,
) -> Entity<DragPreview> {
    cx.new(|_| DragPreview(row.title.clone()))
}

/// Tracks a drag over `target`, a row of `list` whose rows are `ids`: the drop goes where the
/// pointer is, above or below its middle.
pub fn tracker(
    list: List,
    ids: Vec<Uuid>,
    target: Uuid,
    shell: Entity<Shell>,
) -> impl Fn(&DragMoveEvent<DraggedRow>, &mut Window, &mut App) + 'static {
    move |e, _, cx| {
        if !e.bounds.contains(&e.event.position) {
            return;
        }
        let (dragged_list, dragged) = {
            let d = e.drag(cx);
            (d.list, d.id)
        };
        if dragged_list != list {
            return;
        }
        let below = e.event.position.y >= e.bounds.center().y;
        let hint = Hint { list, anchors: drop_anchors(&ids, dragged, target, below) };
        shell.update(cx, |sh, cx| {
            if sh.reorder != Some(hint) {
                sh.reorder = Some(hint);
                cx.notify();
            }
        });
    }
}

/// The line that shows where the row being dragged lands, drawn on `row` (which must be relative):
/// above the row it goes before, or below the row it goes after when it goes last.
pub fn marker(hint: Option<Hint>, list: List, row: Uuid, cx: &App) -> Option<AnyElement> {
    if !cx.has_active_drag() {
        return None;
    }
    let (after, before) = hint.filter(|h| h.list == list)?.anchors?;
    let top = before == Some(row);
    let bottom = before.is_none() && after == Some(row);
    (top || bottom).then(|| {
        div()
            .id("drop-line")
            .test_support()
            .absolute()
            .left(px(4.))
            .right(px(4.))
            .h(px(2.))
            .rounded_full()
            .bg(style::accent())
            .when(top, |d| d.top(px(-2.)))
            .when(bottom, |d| d.bottom(px(-2.)))
            .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(i: u128) -> Uuid {
        Uuid::from_u128(i)
    }

    #[test]
    fn a_row_dropped_on_another_goes_above_or_below_it_and_staying_put_moves_nothing() {
        let ids = [n(1), n(2), n(3)];
        assert_eq!(drop_anchors(&ids, n(3), n(1), false), Some((None, Some(n(1)))));
        assert_eq!(drop_anchors(&ids, n(3), n(1), true), Some((Some(n(1)), Some(n(2)))));
        assert_eq!(drop_anchors(&ids, n(1), n(3), true), Some((Some(n(3)), None)));
        // Onto itself, or onto the half of a neighbour next to it: where it already is.
        assert_eq!(drop_anchors(&ids, n(2), n(2), true), None);
        assert_eq!(drop_anchors(&ids, n(1), n(2), false), None);
        assert_eq!(drop_anchors(&ids, n(3), n(2), true), None);
        // Not in the list: nothing.
        assert_eq!(drop_anchors(&ids, n(9), n(1), false), None);
        assert_eq!(drop_anchors(&ids, n(1), n(9), false), None);
    }
}
