//! Wakes WebSocket connections: after a commit, the workspace's head moves; after a deactivation
//! or a password change, the person's connections re-check their session.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Hub {
    heads: Arc<Mutex<HashMap<Uuid, watch::Sender<i64>>>>,
    people: Arc<Mutex<HashMap<Uuid, watch::Sender<u64>>>>,
}

impl Hub {
    pub fn head(&self, ws: Uuid) -> watch::Receiver<i64> {
        self.heads.lock().unwrap().entry(ws).or_insert_with(|| watch::channel(0).0).subscribe()
    }

    pub fn committed(&self, ws: Uuid, seq: i64) {
        let heads = self.heads.lock().unwrap();
        if let Some(tx) = heads.get(&ws) {
            tx.send_if_modified(|head| {
                let moved = seq > *head;
                if moved {
                    *head = seq;
                }
                moved
            });
        }
    }

    pub fn person(&self, user: Uuid) -> watch::Receiver<u64> {
        self.people.lock().unwrap().entry(user).or_insert_with(|| watch::channel(0).0).subscribe()
    }

    /// The person's sessions or access changed: their connections check again.
    pub fn recheck(&self, user: Uuid) {
        if let Some(tx) = self.people.lock().unwrap().get(&user) {
            tx.send_modify(|n| *n += 1);
        }
    }
}
