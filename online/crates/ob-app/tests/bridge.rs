//! M0 bridge spike: a Tokio runtime beside GPUI, one channel into the UI loop, a scripted transport.
use std::time::{Duration, Instant};

use futures_util::StreamExt as _;
use gpui_kit::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div};
use ob_app::{
    net::{runtime, transport::ScriptedTransport},
    state::replica::{Replica, SyncState},
};
use ob_shared::wire::{EventEnvelope, ServerFrame};

fn ev(seq: i64, kind: &str) -> ServerFrame {
    ServerFrame::Ev(EventEnvelope {
        seq,
        at: chrono::DateTime::from_timestamp(0, 0).unwrap(),
        actor: None,
        scope: "all".into(),
        scope_id: None,
        kind: kind.into(),
        data: serde_json::Value::Null,
    })
}

/// Lets real threads (the Tokio runtime) finish work, running GPUI's queue meanwhile.
fn wait_until(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
    let start = Instant::now();
    while !done(cx) {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Applies frames from `frames` to `replica` in arrival order, on the UI thread.
fn pump(
    cx: &mut TestAppContext,
    replica: &Entity<Replica>,
    mut frames: futures_channel::mpsc::UnboundedReceiver<ServerFrame>,
) {
    let replica = replica.clone();
    cx.update(|cx| {
        cx.spawn(async move |cx| {
            while let Some(frame) = frames.next().await {
                replica.update(cx, |r, cx| {
                    r.apply(frame);
                    cx.notify();
                });
            }
        })
        .detach();
    });
}

#[gpui_kit::test]
fn tokio_result_reaches_an_entity(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(runtime::init);
    let replica = cx.new(|_| Replica::default());
    let r = replica.clone();
    cx.update(|cx| {
        runtime::spawn(
            cx,
            async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                std::thread::current().name().map(str::to_string)
            },
            move |thread, cx| {
                r.update(cx, |r, _| r.applied.push((0, thread.unwrap_or_default())));
            },
        )
    });
    wait_until(cx, |cx| replica.read_with(cx, |r, _| !r.applied.is_empty()));
    let (_, thread) = replica.read_with(cx, |r, _| r.applied[0].clone());
    assert_eq!(thread, "ob-net", "the work ran on the network runtime");
}

#[gpui_kit::test]
fn ws_frames_apply_in_order(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(runtime::init);
    let replica = cx.new(|_| Replica::default());
    let (tx, rx) = futures_channel::mpsc::unbounded();
    pump(cx, &replica, rx);
    // A network task delivers 200 events with uneven gaps, as a socket does.
    let handle = cx.update(|cx| runtime::handle(cx));
    handle.spawn(async move {
        tx.unbounded_send(ServerFrame::Hello { conn_id: uuid::Uuid::nil(), head_seq: 0 }).unwrap();
        for seq in 1..=200 {
            if seq % 17 == 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            tx.unbounded_send(ev(seq, "task.updated")).unwrap();
        }
    });
    wait_until(cx, |cx| replica.read_with(cx, |r, _| r.head_seq == 200));
    replica.read_with(cx, |r, _| {
        assert_eq!(r.state, SyncState::Live);
        let seqs: Vec<i64> = r.applied.iter().map(|a| a.0).collect();
        assert_eq!(seqs, (1..=200).collect::<Vec<_>>(), "every event, once, in order");
    });
}

struct Feed {
    replica: Entity<Replica>,
}

impl Render for Feed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.replica.read(cx);
        div().flex().flex_col().children(r.applied.iter().map(|(seq, kind)| div().child(format!("{seq} {kind}"))))
    }
}

#[gpui_kit::test]
fn scripted_transport_drives_a_view_deterministically(cx: &mut TestAppContext) {
    let replica = cx.new(|_| Replica::default());
    let (mut script, frames) = ScriptedTransport::new([
        ServerFrame::Hello { conn_id: uuid::Uuid::nil(), head_seq: 0 },
        ev(1, "task.created"),
        ev(2, "task.moved"),
        ev(4, "task.updated"), // a gap: the view must stop and ask for a resync
        ev(5, "task.updated"),
    ]);
    pump(cx, &replica, frames);
    let r = replica.clone();
    let window = cx.add_window(|_, _| Feed { replica: r });
    let mut seen = Vec::new();
    while script.step(1) == 1 {
        cx.run_until_parked();
        window.update(cx, |_, window, _cx| window.refresh()).unwrap();
        cx.run_until_parked();
        seen.push(replica.read_with(cx, |r, _| (r.head_seq, r.applied.len())));
    }
    assert_eq!(seen, vec![(0, 0), (1, 1), (2, 2), (2, 2), (2, 2)]);
    assert!(replica.read_with(cx, |r, _| r.state == SyncState::NeedsResync));
    assert_eq!(script.remaining(), 0);
}
