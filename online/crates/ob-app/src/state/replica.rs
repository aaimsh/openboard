//! The client's copy of the workspace, advanced by the server's ordered events. Pure: no GPUI.
use ob_shared::wire::{EventEnvelope, ServerFrame};

#[derive(Debug, Default, PartialEq)]
pub enum SyncState {
    #[default]
    Connecting,
    Live,
    /// A gap or a too-old cursor: the client must reload the snapshot.
    NeedsResync,
}

#[derive(Debug, Default)]
pub struct Replica {
    pub head_seq: i64,
    pub state: SyncState,
    /// The kinds applied, in order (the spike's stand-in for the real store).
    pub applied: Vec<(i64, String)>,
}

impl Replica {
    /// Applies one frame. Events apply strictly in sequence: a repeat is ignored, a gap stops
    /// applying and asks for a resync.
    pub fn apply(&mut self, frame: ServerFrame) {
        match frame {
            ServerFrame::Hello { .. } => self.state = SyncState::Live,
            ServerFrame::Ev(ev) => self.apply_event(ev),
            ServerFrame::Resync { .. } => self.state = SyncState::NeedsResync,
            _ => {}
        }
    }

    fn apply_event(&mut self, ev: EventEnvelope) {
        if self.state == SyncState::NeedsResync || ev.seq <= self.head_seq {
            return;
        }
        if ev.seq != self.head_seq + 1 {
            self.state = SyncState::NeedsResync;
            return;
        }
        self.head_seq = ev.seq;
        self.applied.push((ev.seq, ev.kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn ev(seq: i64, kind: &str) -> ServerFrame {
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

    #[test]
    fn events_apply_in_order_repeats_are_ignored_and_gaps_ask_for_resync() {
        let mut r = Replica::default();
        for f in [ev(1, "a"), ev(2, "b"), ev(2, "b"), ev(3, "c")] {
            r.apply(f);
        }
        assert_eq!(r.head_seq, 3);
        assert_eq!(r.applied.len(), 3);
        r.apply(ev(5, "e"));
        assert_eq!(r.state, SyncState::NeedsResync);
        r.apply(ev(4, "d"));
        assert_eq!(r.head_seq, 3, "nothing applies until the resync");
    }
}
