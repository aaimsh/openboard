//! Comments on work items: read with the item (`get_task`), and added with `add_comment`. Read as
//! people see them (mentions, images and files by name); `@Full Name` written by an agent becomes a
//! real mention.
use ob_shared::chat::plain_text;
use ob_shared::records::{CommentRecord, Snapshot};
use serde_json::{Value, json};

use crate::Api;
use crate::agent::{Agent, AgentError, Args, find_task};
use crate::chat::with_mentions;

pub(crate) fn comment_json(snap: &Snapshot, comment: &CommentRecord) -> Value {
    let mut value = json!({
        "id": comment.id,
        "author": snap.people.get(&comment.author_id).map(|p| p.name.as_str()),
        "at": comment.created_at,
    });
    if comment.deleted_at.is_some() {
        value["deleted"] = json!(true);
    } else {
        value["text"] = json!(plain_text(&comment.body));
        if comment.edited_at.is_some() {
            value["edited"] = json!(true);
        }
    }
    value
}

impl<A: Api> Agent<A> {
    /// The item's comments, oldest first (the newest 500).
    pub(crate) async fn comments(&self, snap: &Snapshot, task: uuid::Uuid) -> Result<Value, AgentError> {
        let comments: Vec<CommentRecord> = self.get(&format!("/tasks/{task}/comments")).await?;
        Ok(json!(comments.iter().map(|c| comment_json(snap, c)).collect::<Vec<_>>()))
    }

    pub(crate) async fn add_comment(&self, args: &Args) -> Result<Value, AgentError> {
        let id = args.required("id")?;
        let text = args.required("text")?;
        let snap = self.snapshot().await?;
        let (ctx, task) = find_task(&snap, &id)?;
        let body = json!({ "body": with_mentions(&snap, &text) });
        let comment: CommentRecord = self.post(&format!("/tasks/{}/comments", task.id), &body).await?;
        let mut value = comment_json(&snap, &comment);
        value["task"] = json!(ctx.task_id(task));
        Ok(value)
    }
}
