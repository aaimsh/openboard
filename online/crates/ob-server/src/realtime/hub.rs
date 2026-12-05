//! Wakes WebSocket connections: after a commit, the workspace's head moves; after a deactivation
//! or a password change, the person's connections re-check their session. It also carries what
//! is live and never stored: who is online (people with a connection open), who is typing, who is
//! editing a page and the text they are typing.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use ob_shared::records::DocLease;
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

/// Something live for a workspace's connections; each decides whether its person may see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveNote {
    Presence {
        ws: Uuid,
        user: Uuid,
        online: bool,
    },
    Typing {
        ws: Uuid,
        channel: Uuid,
        user: Uuid,
    },
    /// Who edits a page now; `None` when nobody does. `from` is the connection that asked, which
    /// was answered already.
    DocLease {
        ws: Uuid,
        from: Option<Uuid>,
        doc: Uuid,
        lease: Option<DocLease>,
    },
    /// The text its holder is typing, not yet saved, from connection `from`.
    DocFrame {
        ws: Uuid,
        from: Uuid,
        doc: Uuid,
        user: Uuid,
        content: Arc<str>,
        until: DateTime<Utc>,
    },
}

#[derive(Clone)]
pub struct Hub {
    heads: Arc<Mutex<HashMap<Uuid, watch::Sender<i64>>>>,
    people: Arc<Mutex<HashMap<Uuid, watch::Sender<u64>>>>,
    /// Open connections per (workspace, person).
    online: Arc<Mutex<HashMap<(Uuid, Uuid), usize>>>,
    live: broadcast::Sender<LiveNote>,
}

impl Default for Hub {
    fn default() -> Self {
        Self {
            heads: Default::default(),
            people: Default::default(),
            online: Default::default(),
            live: broadcast::channel(1024).0,
        }
    }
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

    pub fn live(&self) -> broadcast::Receiver<LiveNote> {
        self.live.subscribe()
    }

    /// A connection opened: the person is online until the returned guard (the last one) drops.
    pub fn connected(&self, ws: Uuid, user: Uuid) -> OnlineGuard {
        let first = {
            let mut online = self.online.lock().unwrap();
            let n = online.entry((ws, user)).or_insert(0);
            *n += 1;
            *n == 1
        };
        if first {
            let _ = self.live.send(LiveNote::Presence { ws, user, online: true });
        }
        OnlineGuard { hub: self.clone(), ws, user }
    }

    /// The people with a connection open to the workspace.
    pub fn online(&self, ws: Uuid) -> Vec<Uuid> {
        let online = self.online.lock().unwrap();
        let mut users: Vec<Uuid> = online.keys().filter(|(w, _)| *w == ws).map(|(_, u)| *u).collect();
        users.sort();
        users
    }

    pub fn typing(&self, ws: Uuid, channel: Uuid, user: Uuid) {
        let _ = self.live.send(LiveNote::Typing { ws, channel, user });
    }

    pub fn doc_lease(&self, ws: Uuid, doc: Uuid, lease: Option<DocLease>, from: Option<Uuid>) {
        let _ = self.live.send(LiveNote::DocLease { ws, from, doc, lease });
    }

    pub fn doc_frame(&self, note: LiveNote) {
        debug_assert!(matches!(note, LiveNote::DocFrame { .. }));
        let _ = self.live.send(note);
    }
}

/// Holds a person online while their connection is open.
pub struct OnlineGuard {
    hub: Hub,
    ws: Uuid,
    user: Uuid,
}

impl Drop for OnlineGuard {
    fn drop(&mut self) {
        let last = {
            let mut online = self.hub.online.lock().unwrap();
            let key = (self.ws, self.user);
            match online.get_mut(&key) {
                Some(n) if *n > 1 => {
                    *n -= 1;
                    false
                }
                Some(_) => {
                    online.remove(&key);
                    true
                }
                None => false,
            }
        };
        if last {
            let _ = self.hub.live.send(LiveNote::Presence { ws: self.ws, user: self.user, online: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_is_online_while_any_of_their_connections_is_open() {
        let hub = Hub::default();
        let mut notes = hub.live();
        let (ws, user) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let first = hub.connected(ws, user);
        let second = hub.connected(ws, user);
        assert_eq!(hub.online(ws), vec![user]);
        assert_eq!(notes.try_recv().unwrap(), LiveNote::Presence { ws, user, online: true });
        assert!(notes.try_recv().is_err(), "the second connection says nothing");
        drop(first);
        assert!(notes.try_recv().is_err(), "still online");
        drop(second);
        assert_eq!(notes.try_recv().unwrap(), LiveNote::Presence { ws, user, online: false });
        assert!(hub.online(ws).is_empty());
        assert!(hub.online(Uuid::from_u128(3)).is_empty());
    }
}
