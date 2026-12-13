//! What travels over the WebSocket. The envelope is stable; event kinds the client does not know
//! are kept as `Unknown` and ignored, so an older client survives a newer server.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One event from the workspace's ordered log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
    DocCreated = "doc.created",
    // Its title, place or archive changed.
    DocUpdated = "doc.updated",
    // Its text was saved.
    DocContent = "doc.content",
    DocDeleted = "doc.deleted",
    // A work item's comments (scope: its project).
    CommentCreated = "comment.created",
    CommentUpdated = "comment.updated",
    CommentDeleted = "comment.deleted",
}

/// A frame from the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientFrame {
    Resume { after_seq: i64 },
    Live { kind: String, data: serde_json::Value },
    Ping,
}

/// Live frames: who is online and who is typing. They carry no seq and are never replayed, so a
/// client that was away has none of them; the server sends who is online after each `resume`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    /// Who is online now, of the people this person can see (after each `resume`).
    Online { users: Vec<Uuid> },
    /// Someone came online or went away.
    Presence { user_id: Uuid, online: bool },
    /// Someone is typing in a channel. To the server, `user_id` is ignored: it is the sender.
    Typing { channel_id: Uuid, user_id: Uuid },
    /// To the server: the sender starts (`editing`) or stops editing a page.
    DocEdit { doc_id: Uuid, editing: bool },
    /// Who holds a page's lease now (nobody when `user_id` is `None`), and until when.
    DocLease { doc_id: Uuid, user_id: Option<Uuid>, until: Option<DateTime<Utc>> },
    /// A page's text in its editor, not saved yet. To the server, `user_id` and `until` are
    /// ignored: it is the sender, and the frame renews their lease.
    DocFrame { doc_id: Uuid, user_id: Uuid, content: String, until: Option<DateTime<Utc>> },
    /// A kind this version doesn't know.
    Unknown,
}

#[derive(Serialize, Deserialize)]
struct OnlineData {
    users: Vec<Uuid>,
}

#[derive(Serialize, Deserialize)]
struct PresenceData {
    user_id: Uuid,
    online: bool,
}

#[derive(Serialize, Deserialize)]
struct DocEditData {
    doc_id: Uuid,
    editing: bool,
}

#[derive(Serialize, Deserialize)]
struct DocLeaseData {
    doc_id: Uuid,
    user_id: Option<Uuid>,
    until: Option<DateTime<Utc>>,
}

#[derive(Serialize, Deserialize)]
struct DocFrameData {
    doc_id: Uuid,
    #[serde(default)]
    user_id: Uuid,
    content: String,
    #[serde(default)]
    until: Option<DateTime<Utc>>,
}

#[derive(Serialize, Deserialize)]
struct TypingData {
    channel_id: Uuid,
    #[serde(default)]
    user_id: Uuid,
}

impl Live {
    pub fn kind(&self) -> &'static str {
        match self {
            Live::Online { .. } => "online",
            Live::Presence { .. } => "presence",
            Live::Typing { .. } => "typing",
            Live::DocEdit { .. } => "doc.edit",
            Live::DocLease { .. } => "doc.lease",
            Live::DocFrame { .. } => "doc.frame",
            Live::Unknown => "unknown",
        }
    }

    pub fn data(&self) -> serde_json::Value {
        let value = match self {
            Live::Online { users } => serde_json::to_value(OnlineData { users: users.clone() }),
            Live::Presence { user_id, online } => {
                serde_json::to_value(PresenceData { user_id: *user_id, online: *online })
            }
            Live::Typing { channel_id, user_id } => {
                serde_json::to_value(TypingData { channel_id: *channel_id, user_id: *user_id })
            }
            Live::DocEdit { doc_id, editing } => {
                serde_json::to_value(DocEditData { doc_id: *doc_id, editing: *editing })
            }
            Live::DocLease { doc_id, user_id, until } => {
                serde_json::to_value(DocLeaseData { doc_id: *doc_id, user_id: *user_id, until: *until })
            }
            Live::DocFrame { doc_id, user_id, content, until } => serde_json::to_value(DocFrameData {
                doc_id: *doc_id,
                user_id: *user_id,
                content: content.clone(),
                until: *until,
            }),
            Live::Unknown => Ok(serde_json::Value::Null),
        };
        value.expect("live frames serialize")
    }

    /// Reads a live frame; anything unknown or malformed is `Unknown`.
    pub fn parse(kind: &str, data: &serde_json::Value) -> Live {
        let parsed = match kind {
            "online" => OnlineData::deserialize(data).map(|d| Live::Online { users: d.users }),
            "presence" => {
                PresenceData::deserialize(data).map(|d| Live::Presence { user_id: d.user_id, online: d.online })
            }
            "typing" => {
                TypingData::deserialize(data).map(|d| Live::Typing { channel_id: d.channel_id, user_id: d.user_id })
            }
            "doc.edit" => {
                DocEditData::deserialize(data).map(|d| Live::DocEdit { doc_id: d.doc_id, editing: d.editing })
            }
            "doc.lease" => DocLeaseData::deserialize(data).map(|d| Live::DocLease {
                doc_id: d.doc_id,
                user_id: d.user_id,
                until: d.until,
            }),
            "doc.frame" => DocFrameData::deserialize(data).map(|d| Live::DocFrame {
                doc_id: d.doc_id,
                user_id: d.user_id,
                content: d.content,
                until: d.until,
            }),
            _ => return Live::Unknown,
        };
        parsed.unwrap_or(Live::Unknown)
    }

    pub fn to_server_frame(&self) -> ServerFrame {
        ServerFrame::Live { kind: self.kind().into(), data: self.data() }
    }

    pub fn to_client_frame(&self) -> ClientFrame {
        ClientFrame::Live { kind: self.kind().into(), data: self.data() }
    }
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
    fn live_frames_round_trip_and_unknown_or_malformed_ones_are_unknown() {
        let frames = [
            Live::Online { users: vec![Uuid::from_u128(1), Uuid::from_u128(2)] },
            Live::Presence { user_id: Uuid::from_u128(3), online: false },
            Live::Typing { channel_id: Uuid::from_u128(4), user_id: Uuid::from_u128(5) },
            Live::DocEdit { doc_id: Uuid::from_u128(6), editing: true },
            Live::DocLease {
                doc_id: Uuid::from_u128(6),
                user_id: Some(Uuid::from_u128(5)),
                until: chrono::DateTime::from_timestamp(30, 0),
            },
            Live::DocLease { doc_id: Uuid::from_u128(6), user_id: None, until: None },
            Live::DocFrame {
                doc_id: Uuid::from_u128(6),
                user_id: Uuid::from_u128(5),
                content: "# دليل\n\nنص".into(),
                until: chrono::DateTime::from_timestamp(30, 0),
            },
        ];
        for live in frames {
            let json = serde_json::to_string(&live.to_server_frame()).unwrap();
            let ServerFrame::Live { kind, data } = serde_json::from_str::<ServerFrame>(&json).unwrap() else {
                panic!("a live frame: {json}")
            };
            assert_eq!(Live::parse(&kind, &data), live);
        }
        // A client says only which channel; the server knows who it is.
        let from_client = serde_json::json!({ "channel_id": Uuid::from_u128(4) });
        assert_eq!(
            Live::parse("typing", &from_client),
            Live::Typing { channel_id: Uuid::from_u128(4), user_id: Uuid::nil() }
        );
        assert_eq!(Live::parse("typing", &serde_json::json!({ "channel": 1 })), Live::Unknown);
        assert_eq!(Live::parse("doc.edit.begin", &serde_json::json!({})), Live::Unknown);
        // A frame from a client names only the page and the text.
        let frame = serde_json::json!({ "doc_id": Uuid::from_u128(6), "content": "x" });
        assert_eq!(
            Live::parse("doc.frame", &frame),
            Live::DocFrame { doc_id: Uuid::from_u128(6), user_id: Uuid::nil(), content: "x".into(), until: None }
        );
        assert_eq!(Live::parse("doc.frame", &serde_json::json!({ "doc_id": Uuid::from_u128(6) })), Live::Unknown);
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

/// What an import loaded (its answer, and the `import.done` event's data).
#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ImportSummary {
    pub projects: u32,
    pub lanes: u32,
    pub labels: u32,
    pub modules: u32,
    pub tasks: u32,
    pub history: u32,
    pub pins: u32,
    /// Cycles are not part of OpenBoard Online.
    pub skipped_cycles: u32,
    /// Pins of cycles, or of items that are not in their project.
    pub skipped_pins: u32,
    /// Tasks whose number was taken by another task in the project.
    pub renumbered: u32,
}
