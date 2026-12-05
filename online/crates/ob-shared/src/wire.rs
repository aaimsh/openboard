//! What travels over the WebSocket. The envelope is stable; event kinds the client does not know
//! are kept as `Unknown` and ignored, so an older client survives a newer server.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One event from the workspace's ordered log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub seq: i64,
    pub at: chrono::DateTime<chrono::Utc>,
    pub actor: Option<Uuid>,
    pub scope: String,
    pub scope_id: Option<Uuid>,
    pub kind: String,
    pub data: serde_json::Value,
}

/// A frame from the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerFrame {
    Hello {
        conn_id: Uuid,
        head_seq: i64,
    },
    Ev(EventEnvelope),
    /// The client's cursor is older than the log keeps: reload the snapshot.
    Resync {
        head_seq: i64,
    },
    /// Presence, typing and doc frames: no seq, never replayed.
    Live {
        kind: String,
        data: serde_json::Value,
    },
    Pong,
    #[serde(other)]
    Unknown,
}

/// A frame from the client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientFrame {
    Resume { after_seq: i64 },
    Live { kind: String, data: serde_json::Value },
    Ping,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_and_unknown_frames_are_kept_apart() {
        let ev = ServerFrame::Ev(EventEnvelope {
            seq: 7,
            at: chrono::DateTime::from_timestamp(0, 0).unwrap(),
            actor: None,
            scope: "project".into(),
            scope_id: Some(Uuid::nil()),
            kind: "task.updated".into(),
            data: serde_json::json!({"title": "تصميم"}),
        });
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.starts_with(r#"{"t":"ev""#), "{json}");
        assert_eq!(serde_json::from_str::<ServerFrame>(&json).unwrap(), ev);
        let future: ServerFrame = serde_json::from_str(r#"{"t":"something_new","x":1}"#).unwrap();
        assert_eq!(future, ServerFrame::Unknown);
    }
}
