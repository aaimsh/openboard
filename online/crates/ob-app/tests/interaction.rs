//! M0 interaction spike: board drag by anchors, the command bar shortcut, one overlay at a time.
use gpui_kit::{AppContext, TestAppContext, test::TestWindowExt};
use ob_app::{
    state::overlay::Overlay,
    views::{
        board::{Board, Lane, MoveRequest},
        shell::{self, Shell},
    },
};

fn lanes() -> Vec<Lane> {
    let lane = |id: &str, cards: &[&str]| Lane {
        id: id.into(),
        title: id.into(),
        cards: cards.iter().map(|c| (c.to_string(), format!("Card {c}"))).collect(),
    };
    vec![lane("todo", &["a", "b"]), lane("doing", &["c", "d", "e"])]
}

#[gpui_kit::test]
fn dragging_a_card_between_lanes_calls_move_with_anchors(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Board::new(lanes()));
    let board = window.root(cx).unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        // Onto the middle of card "d": the lower half lands after it.
        window.drag_to("card-a", "card-d", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let moves = board.read_with(cx, |b, _| b.moves.clone());
    assert_eq!(
        moves,
        vec![MoveRequest { card: "a".into(), lane: "doing".into(), after: Some("d".into()), before: Some("e".into()) }]
    );
}

#[gpui_kit::test]
fn secondary_k_opens_the_palette(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::bind_keys(cx);
    });
    let window = cx.add_window(|_, cx| Shell::new(cx));
    let shell = window.root(cx).unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        let focus = shell.read(cx).focus.clone();
        window.focus(&focus, cx);
        window.render_frame(cx);
        window.press(if cfg!(target_os = "macos") { "cmd-k" } else { "ctrl-k" }, cx);
    })
    .unwrap();
    assert_eq!(shell.read_with(cx, |s, _| s.overlays.current().cloned()), Some(Overlay::Palette));
}

#[gpui_kit::test]
fn only_one_overlay_is_open(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        shell::bind_keys(cx);
    });
    let window = cx.add_window(|_, cx| Shell::new(cx));
    let shell = window.root(cx).unwrap();
    let secondary = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
    cx.update_window(window.into(), |_, window, cx| {
        let focus = shell.read(cx).focus.clone();
        window.focus(&focus, cx);
        window.render_frame(cx);
        window.press(&format!("{secondary}-k"), cx);
        window.press(&format!("{secondary}-n"), cx);
    })
    .unwrap();
    assert_eq!(shell.read_with(cx, |s, _| s.overlays.current().cloned()), Some(Overlay::NewTask), "the palette closed");
    cx.update_window(window.into(), |_, window, cx| window.press("escape", cx)).unwrap();
    assert_eq!(shell.read_with(cx, |s, _| s.overlays.current().cloned()), None);
}
