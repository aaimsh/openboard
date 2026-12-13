//! The tools for chat and people: channels and direct messages to list, read, search and post to,
//! and the workspace's people. Messages are read as people see them (mentions by name); `@Name`
//! written by an agent becomes a real mention, as picking the name in the app makes one.
use ob_client::{chat, query};
use ob_shared::chat::{person_mention, plain_text};
use ob_shared::model::ChannelKind;
use ob_shared::records::{ChannelRecord, DocRecord, MessageRecord, PersonRecord, Snapshot};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::Api;
use crate::agent::{Agent, AgentError, Args, find_named, invalid};

/// The server's search answer, as far as the tools read it.
#[derive(Deserialize)]
pub(crate) struct Found {
    #[serde(default)]
    pub messages: Vec<MessageRecord>,
    #[serde(default)]
    pub docs: Vec<DocRecord>,
}

/// The server's search (what Cmd-K finds): every word must match.
pub(crate) async fn search<A: Api>(agent: &Agent<A>, args: &Args) -> Result<Found, AgentError> {
    let words = args.required("query")?;
    let limit = args.0.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1, 100);
    let ws = agent.workspace().await?;
    agent.get(&format!("/workspaces/{ws}/search?q={}&limit={limit}", encode(&words))).await
}

/// Percent-encodes a query parameter's value.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `@Maya Chen` (the person's whole name, any case for Latin letters) as the mention the app
/// stores, `@[Maya Chen](user:<id>)`, so the person is told. Longer names first, so "@Maya Chen"
/// isn't taken for a "Maya". Mentions already written as markup, emails and unknown names stay.
pub fn with_mentions(snap: &Snapshot, text: &str) -> String {
    let mut people: Vec<&PersonRecord> =
        snap.people.values().filter(|p| !p.deactivated && !p.name.trim().is_empty()).collect();
    people.sort_by_key(|p| std::cmp::Reverse(p.name.trim().len()));
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'scan: while let Some(found) = text[i..].find('@') {
        let at = i + found;
        out.push_str(&text[i..at]);
        let starts_word = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let rest = &text[at + 1..];
        if starts_word {
            for person in &people {
                let name = person.name.trim();
                let Some(head) = rest.get(..name.len()) else { continue };
                let ends_word = rest[name.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
                if head.eq_ignore_ascii_case(name) && ends_word {
                    out.push_str(&person_mention(person.id, name));
                    i = at + 1 + name.len();
                    continue 'scan;
                }
            }
        }
        out.push('@');
        i = at + 1;
    }
    out.push_str(&text[i..]);
    out
}

fn kind(channel: &ChannelRecord) -> &'static str {
    match channel.kind {
        ChannelKind::Public => "public",
        ChannelKind::Private => "private",
        ChannelKind::Project => "project",
        ChannelKind::Dm => "direct",
    }
}

fn channel_json(snap: &Snapshot, channel: &ChannelRecord) -> Value {
    let mut value = json!({
        "id": channel.id,
        "name": chat::title(snap, channel),
        "kind": kind(channel),
        "unread": snap.reads.get(&channel.id).map_or(0, |r| r.unread),
        "can_post": chat::can_post(snap, channel.id),
    });
    if !channel.topic.trim().is_empty() {
        value["topic"] = json!(channel.topic);
    }
    if let Some(project) = channel.project_id.and_then(|p| snap.projects.get(&p)) {
        value["project"] = json!(project.key);
    }
    if matches!(channel.kind, ChannelKind::Private) {
        let names: Vec<&str> = chat::members(snap, channel.id)
            .iter()
            .filter_map(|u| snap.people.get(u))
            .map(|p| p.name.as_str())
            .collect();
        value["members"] = json!(names);
    }
    value
}

fn message_json(snap: &Snapshot, message: &MessageRecord) -> Value {
    let mut value = json!({
        "id": message.id,
        "seq": message.seq,
        "author": snap.people.get(&message.author_id).map(|p| p.name.as_str()),
        "at": message.created_at,
    });
    if message.deleted_at.is_some() {
        value["deleted"] = json!(true);
    } else {
        value["text"] = json!(plain_text(&message.body));
        if message.edited_at.is_some() {
            value["edited"] = json!(true);
        }
    }
    value
}

/// A channel by id or name (`general`, `#general`), or a person's direct message by their name
/// or email.
enum Target<'a> {
    Channel(&'a ChannelRecord),
    Person(&'a PersonRecord),
}

fn target<'a>(snap: &'a Snapshot, wanted: &str) -> Result<Target<'a>, AgentError> {
    let wanted = wanted.trim();
    if let Ok(id) = Uuid::parse_str(wanted) {
        return snap.channels.get(&id).map(Target::Channel).ok_or_else(|| invalid(format!("No channel {id}.")));
    }
    let (named, _) = chat::sidebar(snap);
    let name = wanted.trim_start_matches('#');
    if let Some(channel) = find_named(&named, name, |c| &c.name) {
        return Ok(Target::Channel(channel));
    }
    let who = wanted.trim_start_matches('@');
    let people: Vec<&PersonRecord> = snap.people.values().filter(|p| p.id != snap.me && !p.deactivated).collect();
    let person = people
        .iter()
        .copied()
        .find(|p| p.email.trim().eq_ignore_ascii_case(who))
        .or_else(|| find_named(&people, who, |p| &p.name));
    match person {
        Some(person) => Ok(Target::Person(person)),
        None => Err(invalid(format!(
            "No channel or person '{wanted}'. Channels: {}. Use list_channels or list_people.",
            crate::agent::known(named.iter().map(|c| c.name.as_str()))
        ))),
    }
}

impl<A: Api> Agent<A> {
    pub(crate) async fn list_people(&self) -> Result<Value, AgentError> {
        let snap = self.snapshot().await?;
        let mut people: Vec<&PersonRecord> = query::members(&snap).into_iter().filter(|p| !p.deactivated).collect();
        people.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(json!(
            people
                .iter()
                .map(|p| json!({ "name": p.name, "email": p.email, "role": p.role.as_str(), "me": p.id == snap.me }))
                .collect::<Vec<_>>()
        ))
    }

    pub(crate) async fn list_channels(&self) -> Result<Value, AgentError> {
        let snap = self.snapshot().await?;
        let (named, dms) = chat::sidebar(&snap);
        Ok(json!(named.into_iter().chain(dms).map(|c| channel_json(&snap, c)).collect::<Vec<_>>()))
    }

    pub(crate) async fn read_messages(&self, args: &Args) -> Result<Value, AgentError> {
        let wanted = args.required("channel")?;
        let limit = args.0.get("limit").and_then(Value::as_u64).unwrap_or(30).clamp(1, 100);
        let snap = self.snapshot().await?;
        let channel = match target(&snap, &wanted)? {
            Target::Channel(channel) => channel,
            Target::Person(person) => chat::dm_with(&snap, person.id)
                .ok_or_else(|| invalid(format!("There are no messages with {} yet.", person.name)))?,
        };
        let mut path = format!("/channels/{}/messages?limit={limit}", channel.id);
        if let Some(before) = args.0.get("before").and_then(Value::as_i64) {
            path.push_str(&format!("&before={before}"));
        }
        let messages: Vec<MessageRecord> = self.get(&path).await?;
        let mut value = json!({
            "channel": channel_json(&snap, channel),
            "messages": messages.iter().map(|m| message_json(&snap, m)).collect::<Vec<_>>(),
        });
        if messages.len() as u64 == limit
            && let Some(first) = messages.first()
        {
            value["older"] = json!(format!("More before this: pass before {}.", first.seq));
        }
        Ok(value)
    }

    pub(crate) async fn search_messages(&self, args: &Args) -> Result<Value, AgentError> {
        let found = search(self, args).await?;
        let snap = self.snapshot().await?;
        Ok(json!(
            found
                .messages
                .iter()
                .map(|m| {
                    let mut value = message_json(&snap, m);
                    if let Some(channel) = snap.channels.get(&m.channel_id) {
                        value["channel"] = json!(chat::title(&snap, channel));
                    }
                    value
                })
                .collect::<Vec<_>>()
        ))
    }

    pub(crate) async fn post_message(&self, args: &Args) -> Result<Value, AgentError> {
        let wanted = args.required("channel")?;
        let text = args.required("text")?;
        let snap = self.snapshot().await?;
        let channel_id = match target(&snap, &wanted)? {
            Target::Channel(channel) => channel.id,
            Target::Person(person) => match chat::dm_with(&snap, person.id) {
                Some(channel) => channel.id,
                None => {
                    let ws = self.workspace().await?;
                    let made: ChannelRecord =
                        self.post(&format!("/workspaces/{ws}/dms"), &json!({ "user_id": person.id })).await?;
                    made.id
                }
            },
        };
        let body = json!({ "body": with_mentions(&snap, &text) });
        let message: MessageRecord = self.post(&format!("/channels/{channel_id}/messages"), &body).await?;
        let mut value = message_json(&snap, &message);
        value["channel_id"] = json!(channel_id);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_are_percent_encoded() {
        assert_eq!(encode("header bug"), "header%20bug");
        assert_eq!(encode("a&b=c"), "a%26b%3Dc");
        assert_eq!(encode("خطة"), "%D8%AE%D8%B7%D8%A9");
    }
}
