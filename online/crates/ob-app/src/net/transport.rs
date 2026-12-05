//! Where server frames come from. The real transport is a WebSocket (built in M2 on `ob-sdk`);
//! the scripted one hands out frames a test chooses, one step at a time, so views can be driven
//! deterministically.
use futures_channel::mpsc;
use ob_shared::wire::ServerFrame;

/// Frames, in arrival order.
pub type Frames = mpsc::UnboundedReceiver<ServerFrame>;

/// A transport whose frames a test releases one step at a time.
pub struct ScriptedTransport {
    script: std::collections::VecDeque<ServerFrame>,
    tx: mpsc::UnboundedSender<ServerFrame>,
}

impl ScriptedTransport {
    pub fn new(script: impl IntoIterator<Item = ServerFrame>) -> (Self, Frames) {
        let (tx, rx) = mpsc::unbounded();
        (Self { script: script.into_iter().collect(), tx }, rx)
    }

    /// Releases the next `n` frames. Returns how many were released.
    pub fn step(&mut self, n: usize) -> usize {
        let mut sent = 0;
        while sent < n {
            let Some(frame) = self.script.pop_front() else { break };
            let _ = self.tx.unbounded_send(frame);
            sent += 1;
        }
        sent
    }

    pub fn remaining(&self) -> usize {
        self.script.len()
    }
}
