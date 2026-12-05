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

impl EventEnvelope {
    pub fn event_kind(&self) -> EventKind {
        EventKind::parse(&self.kind)
    }
}

macro_rules! event_kinds {
    ($($variant:ident = $text:literal),+ $(,)?) => {
        /// The event kinds this build knows. Anything else is `Unknown` and is ignored.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum EventKind {
            $(#[serde(rename = $text)] $variant,)+
            #[serde(other)]
            Unknown,
        }

        impl EventKind {
            pub fn as_str(self) -> &'static str {
                match self { $(EventKind::$variant => $text,)+ EventKind::Unknown => "unknown" }
            }

            pub fn parse(value: &str) -> Self {
                match value { $($text => EventKind::$variant,)+ _ => EventKind::Unknown }
            }
        }
    };
}

event_kinds! {
    WorkspaceUpdated = "workspace.updated",
    MemberJoined = "member.joined",
    MemberUpdated = "member.updated",
    AccessProjectGranted = "access.project_granted",
    AccessProjectRevoked = "access.project_revoked",
    // The people this person may see changed: reload the snapshot.
    AccessPeopleChanged = "access.people_changed",
    InviteCreated = "invite.created",
    InviteUpdated = "invite.updated",
    ProjectCreated = "project.created",
    ProjectUpdated = "project.updated",
    ProjectDeleted = "project.deleted",
    ProjectMemberSet = "project.member_set",
    ProjectMemberRemoved = "project.member_removed",
    LaneCreated = "lane.created",
    LaneUpdated = "lane.updated",
    LaneDeleted = "lane.deleted",
    LabelCreated = "label.created",
    LabelUpdated = "label.updated",
    LabelDeleted = "label.deleted",
    ModuleCreated = "module.created",
    ModuleUpdated = "module.updated",
    ModuleDeleted = "module.deleted",
    TaskCreated = "task.created",
    TaskUpdated = "task.updated",
    TaskDeleted = "task.deleted",
    PinCreated = "pin.created",
    PinDeleted = "pin.deleted",
    ImportDone = "import.done",
    ChannelCreated = "channel.created",
    ChannelUpdated = "channel.updated",
    ChannelMemberAdded = "channel.member_added",
    ChannelMemberRemoved = "channel.member_removed",
    // Let into, or out of, a private channel or a direct message (to that person only).
    AccessChannelGranted = "access.channel_granted",
    AccessChannelRevoked = "access.channel_revoked",
    MessageCreated = "message.created",
    MessageUpdated = "message.updated",
    MessageDeleted = "message.deleted",
    // One's own read state moved (to that person only).
    ChannelRead = "channel.read",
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

    #[test]
    fn unknown_event_kinds_deserialize_to_unknown() {
        assert_eq!(serde_json::from_str::<EventKind>(r#""task.updated""#).unwrap(), EventKind::TaskUpdated);
        assert_eq!(serde_json::from_str::<EventKind>(r#""task.flurbed""#).unwrap(), EventKind::Unknown);
        let json = r#"{"t":"ev","seq":3,"at":"2026-12-05T00:00:00Z","actor":null,"scope":"all","scope_id":null,"kind":"poll.created","data":{}}"#;
        let ServerFrame::Ev(ev) = serde_json::from_str::<ServerFrame>(json).unwrap() else { panic!("an event") };
        assert_eq!(ev.event_kind(), EventKind::Unknown);
        assert_eq!(ev.kind, "poll.created");
        assert_eq!(EventKind::parse(EventKind::LaneCreated.as_str()), EventKind::LaneCreated);
    }
}
