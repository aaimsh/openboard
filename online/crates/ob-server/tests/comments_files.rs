//! Comments on work items, and files put in the workspace: who may write and read them, their
//! events, and where comments that mention a work item or a page are listed.
mod common;

use common::{World, id};
use ob_sdk::Client;
use ob_shared::chat::{file_mention, person_mention};
use ob_shared::records::{CommentRecord, FileRecord};
use ob_shared::wire::EventEnvelope;
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

async fn comment(client: &Client, task: Uuid, body: &str) -> CommentRecord {
    client.post(&format!("/tasks/{task}/comments"), &json!({ "body": body })).await.unwrap()
}

async fn comments(client: &Client, task: Uuid) -> Vec<CommentRecord> {
    client.get(&format!("/tasks/{task}/comments")).await.unwrap()
}

async fn events_after(w: &World, client: &Client, after: i64) -> Vec<EventEnvelope> {
    let page: Value = client.get(&format!("/workspaces/{}/events?after={after}", w.ws)).await.unwrap();
    serde_json::from_value(page["events"].clone()).unwrap()
}

async fn head(w: &World) -> i64 {
    let snap: Value = w.owner.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    snap["head_seq"].as_i64().unwrap()
}

/// A project with one work item: (project, task).
async fn project_with_task(w: &World, name: &str, private: bool) -> (Uuid, Uuid) {
    let project = if private { w.private_project(&w.owner, name).await } else { w.project(&w.owner, name).await };
    let project = id(&project);
    let lane = w.lane(&w.owner, project, "todo").await;
    let task = id(&w.task(&w.owner, lane, project, "Fix the header").await);
    (project, task)
}

/// Puts `bytes` in the workspace as `name`, at `place` (`project=<id>`, `channel=<id>` or "").
async fn upload(w: &World, client: &Client, place: &str, name: &str, bytes: &[u8]) -> Result<FileRecord, u16> {
    let url = format!("{}/api/v1/workspaces/{}/files?name={}&{place}", w.server.base, w.ws, urlencode(name));
    let res = reqwest::Client::new()
        .post(url)
        .bearer_auth(client.token().unwrap())
        .header("content-type", "application/octet-stream")
        .body(bytes.to_vec())
        .send()
        .await
        .unwrap();
    let status = res.status().as_u16();
    if status >= 300 {
        return Err(status);
    }
    Ok(res.json().await.unwrap())
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b == b'.' { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The file's answer: status, content type, disposition and bytes.
async fn download(w: &World, client: &Client, file: Uuid) -> (u16, String, String, Vec<u8>) {
    let res = reqwest::Client::new()
        .request(Method::GET, format!("{}/api/v1/files/{file}", w.server.base))
        .bearer_auth(client.token().unwrap())
        .send()
        .await
        .unwrap();
    let status = res.status().as_u16();
    let header = |name: &str| res.headers().get(name).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    let (kind, disposition) = (header("content-type"), header("content-disposition"));
    (status, kind, disposition, res.bytes().await.unwrap().to_vec())
}

#[tokio::test]
async fn people_who_see_a_work_item_comment_on_it_and_authors_edit_and_delete_their_own() {
    let w = World::new().await;
    let (project, task) = project_with_task(&w, "Web", true).await;
    let (viewer, viewer_id) = w.join("Vera Viewer", "guest", &[(project, "viewer")]).await;
    let (outsider, _) = w.join("Otto Outsider", "member", &[]).await;

    let first = comment(&w.owner, task, &format!("Can you look, {}?", person_mention(viewer_id, "Vera Viewer"))).await;
    assert_eq!(first.task_id, task);
    assert_eq!(first.project_id, project);
    assert_eq!(first.mentions, vec![viewer_id]);
    // A viewer can't change the work item, but comments on it.
    let reply = comment(&viewer, task, "Looking now").await;
    let list = comments(&viewer, task).await;
    assert_eq!(list.iter().map(|c| c.id).collect::<Vec<_>>(), vec![first.id, reply.id]);

    // Someone who can't see the private project finds nothing.
    let hidden = outsider.get::<Vec<CommentRecord>>(&format!("/tasks/{task}/comments")).await.unwrap_err();
    assert_eq!(hidden.status(), Some(404));
    let hidden = outsider.post::<_, Value>(&format!("/tasks/{task}/comments"), &json!({ "body": "hi" })).await;
    assert_eq!(hidden.unwrap_err().status(), Some(404));

    // Empty text is refused; posting again with the same id doesn't post twice.
    let empty = w.owner.post::<_, Value>(&format!("/tasks/{task}/comments"), &json!({ "body": "  " })).await;
    assert_eq!(empty.unwrap_err().field(), Some("body"));
    let mine = Uuid::new_v4();
    for _ in 0..2 {
        let c: CommentRecord =
            w.owner.post(&format!("/tasks/{task}/comments"), &json!({ "id": mine, "body": "Once" })).await.unwrap();
        assert_eq!(c.id, mine);
    }
    assert_eq!(comments(&w.owner, task).await.len(), 3);

    // Only the author edits or deletes.
    let other = viewer.patch::<_, Value>(&format!("/comments/{}", first.id), &json!({ "body": "mine now" })).await;
    assert_eq!(other.unwrap_err().status(), Some(403));
    assert_eq!(viewer.delete(&format!("/comments/{}", first.id)).await.unwrap_err().status(), Some(403));
    let edited: CommentRecord =
        w.owner.patch(&format!("/comments/{}", first.id), &json!({ "body": "Edited" })).await.unwrap();
    assert_eq!(edited.body, "Edited");
    assert!(edited.edited_at.is_some());
    assert!(edited.mentions.is_empty());
    viewer.delete(&format!("/comments/{}", reply.id)).await.unwrap();
    let list = comments(&w.owner, task).await;
    let gone = list.iter().find(|c| c.id == reply.id).unwrap();
    assert!(gone.deleted_at.is_some());
    assert_eq!(gone.body, "");
    let again = viewer.patch::<_, Value>(&format!("/comments/{}", reply.id), &json!({ "body": "back" })).await;
    assert_eq!(again.unwrap_err().code(), Some("deleted"));
}

#[tokio::test]
async fn comments_are_events_of_the_project_and_an_edit_rewrites_the_old_text_away() {
    let w = World::new().await;
    let (project, task) = project_with_task(&w, "Web", false).await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let (elsewhere, _) = project_with_task(&w, "Elsewhere", true).await;
    let (other_guest, _) = w.join("Gil Guest", "guest", &[(elsewhere, "viewer")]).await;
    let before = head(&w).await;
    let c = comment(&w.owner, task, "secret draft").await;
    w.owner.patch::<_, CommentRecord>(&format!("/comments/{}", c.id), &json!({ "body": "final" })).await.unwrap();

    let seen = events_after(&w, &member, before).await;
    let kinds: Vec<&str> = seen.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, vec!["comment.created", "comment.updated"]);
    assert!(seen.iter().all(|e| e.data["body"] == "final"), "{seen:?}");
    assert_eq!(seen[0].data["task_id"], json!(task));
    assert_eq!(seen[0].data["project_id"], json!(project));
    // A guest without the project gets none of them.
    assert!(events_after(&w, &other_guest, before).await.is_empty());

    w.owner.delete(&format!("/comments/{}", c.id)).await.unwrap();
    let seen = events_after(&w, &member, before).await;
    assert_eq!(seen.len(), 3);
    assert!(seen.iter().all(|e| e.data["body"] == ""), "{seen:?}");
}

#[tokio::test]
async fn an_archived_work_item_or_project_keeps_its_comments_read_only() {
    let w = World::new().await;
    let (project, task) = project_with_task(&w, "Web", false).await;
    let c = comment(&w.owner, task, "before").await;
    w.owner.post::<_, Value>(&format!("/tasks/{task}/archive"), &json!({})).await.unwrap();
    let refused = w.owner.post::<_, Value>(&format!("/tasks/{task}/comments"), &json!({ "body": "x" })).await;
    assert_eq!(refused.unwrap_err().status(), Some(403));
    let refused = w.owner.patch::<_, Value>(&format!("/comments/{}", c.id), &json!({ "body": "x" })).await;
    assert_eq!(refused.unwrap_err().status(), Some(403));
    assert_eq!(comments(&w.owner, task).await.len(), 1);
    w.owner.post::<_, Value>(&format!("/tasks/{task}/restore"), &json!({})).await.unwrap();
    w.owner.post::<_, Value>(&format!("/projects/{project}/archive"), &json!({})).await.unwrap();
    let refused = w.owner.post::<_, Value>(&format!("/tasks/{task}/comments"), &json!({ "body": "x" })).await;
    assert_eq!(refused.unwrap_err().status(), Some(403));
    let file = upload(&w, &w.owner, &format!("project={project}"), "a.png", PNG).await;
    assert_eq!(file.unwrap_err(), 403);
}

#[tokio::test]
async fn comments_that_mention_a_work_item_or_a_page_are_listed_for_those_who_see_them() {
    let w = World::new().await;
    let (web, task) = project_with_task(&w, "Web", false).await;
    let (secret, secret_task) = project_with_task(&w, "Secret", true).await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let key: String =
        sqlx::query_scalar("SELECT key FROM project WHERE id = $1").bind(web).fetch_one(w.server.pool()).await.unwrap();
    let page: Value = w
        .owner
        .post(&format!("/workspaces/{}/docs", w.ws), &json!({ "title": "Plan", "project_id": web }))
        .await
        .unwrap();
    let page = id(&page);

    let open = comment(&w.owner, task, &format!("Same as @{key}-1, see @[Plan](doc:{page})")).await;
    let hidden = comment(&w.owner, secret_task, &format!("Blocks @{key}-1 and @[Plan](doc:{page})")).await;
    comment(&w.owner, task, &format!("Not a mention: `@{key}-1` @{key}-10")).await;
    let _ = secret;

    let listed: Vec<CommentRecord> = w.owner.get(&format!("/tasks/{task}/comment-mentions")).await.unwrap();
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![hidden.id, open.id]);
    let listed: Vec<CommentRecord> = member.get(&format!("/tasks/{task}/comment-mentions")).await.unwrap();
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![open.id]);
    let listed: Vec<CommentRecord> = member.get(&format!("/docs/{page}/comment-mentions")).await.unwrap();
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![open.id]);
    let listed: Vec<CommentRecord> = w.owner.get(&format!("/docs/{page}/comment-mentions")).await.unwrap();
    assert_eq!(listed.len(), 2);
}

#[tokio::test]
async fn files_are_read_by_whoever_sees_where_they_were_put() {
    let w = World::new().await;
    let (project, _) = project_with_task(&w, "Web", true).await;
    let (guest, _) = w.join("Gus Guest", "guest", &[(project, "viewer")]).await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;

    // A viewer can put a file in the project (to comment with), and an image is known by its bytes.
    let shot = upload(&w, &guest, &format!("project={project}"), "C:\\shots\\صورة.png", PNG).await.unwrap();
    assert!(shot.image);
    assert_eq!(shot.name, "صورة.png");
    assert_eq!(shot.content_type, "image/png");
    assert_eq!(shot.size, PNG.len() as i64);
    let (status, kind, disposition, bytes) = download(&w, &w.owner, shot.id).await;
    assert_eq!((status, kind.as_str()), (200, "image/png"));
    assert!(disposition.starts_with("inline;"), "{disposition}");
    assert!(disposition.contains("filename*=UTF-8''%D8%B5%D9%88%D8%B1%D8%A9.png"), "{disposition}");
    assert_eq!(bytes, PNG);
    // Someone who can't see the project finds nothing, by either address.
    assert_eq!(download(&w, &member, shot.id).await.0, 404);
    let named = member.get::<Value>(&format!("/files/{}/x.png", shot.id)).await.unwrap_err();
    assert_eq!(named.status(), Some(404));
    let info: FileRecord = guest.get(&format!("/files/{}/info", shot.id)).await.unwrap();
    assert_eq!(info, shot);

    // Anything that isn't one of the images is bytes to download, whatever its name says.
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";
    let drawing = upload(&w, &w.owner, &format!("project={project}"), "logo.svg", svg).await.unwrap();
    assert!(!drawing.image);
    let (status, kind, disposition, _) = download(&w, &guest, drawing.id).await;
    assert_eq!((status, kind.as_str()), (200, "application/octet-stream"));
    assert!(disposition.starts_with("attachment;"), "{disposition}");

    // The workspace's pages: not guests.
    let notes = upload(&w, &member, "", "notes.txt", b"hello").await.unwrap();
    assert_eq!(notes.project_id, None);
    assert_eq!(download(&w, &w.owner, notes.id).await.0, 200);
    assert_eq!(download(&w, &guest, notes.id).await.0, 404);
    assert_eq!(upload(&w, &guest, "", "x.txt", b"x").await.unwrap_err(), 404);

    // A channel: who can see it.
    let channel: Value = w
        .owner
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": "private", "name": "core", "members": [] }))
        .await
        .unwrap();
    let channel = id(&channel);
    let pic = upload(&w, &w.owner, &format!("channel={channel}"), "a.png", PNG).await.unwrap();
    assert_eq!(download(&w, &member, pic.id).await.0, 404);
    assert_eq!(upload(&w, &member, &format!("channel={channel}"), "a.png", PNG).await.unwrap_err(), 404);

    // Refused: no name, nothing in it, two places, a project out of sight.
    assert_eq!(upload(&w, &w.owner, "", "  ", b"x").await.unwrap_err(), 422);
    assert_eq!(upload(&w, &w.owner, "", "a.txt", b"").await.unwrap_err(), 422);
    let both = format!("project={project}&channel={channel}");
    assert_eq!(upload(&w, &w.owner, &both, "a.txt", b"x").await.unwrap_err(), 422);
    assert_eq!(upload(&w, &member, &format!("project={project}"), "a.txt", b"x").await.unwrap_err(), 404);
}

#[tokio::test]
async fn files_in_text_read_as_their_names_and_comments_find_them() {
    let w = World::new().await;
    let (project, task) = project_with_task(&w, "Web", false).await;
    let shot = upload(&w, &w.owner, &format!("project={project}"), "header.png", PNG).await.unwrap();
    let text = format!("The broken header: {}", file_mention(shot.id, &shot.name, shot.image));
    assert_eq!(text, format!("The broken header: @[header.png](image:{})", shot.id));
    comment(&w.owner, task, &text).await;
    let norm: String = sqlx::query_scalar("SELECT body_norm FROM comment").fetch_one(w.server.pool()).await.unwrap();
    assert_eq!(norm, "the broken header: header.png");
}

#[tokio::test]
async fn a_file_larger_than_the_limit_is_refused() {
    let w = World::new().await;
    let (project, _) = project_with_task(&w, "Web", false).await;
    let big = vec![0u8; 25 * 1024 * 1024 + 1];
    assert_eq!(upload(&w, &w.owner, &format!("project={project}"), "big.bin", &big).await.unwrap_err(), 413);
    let fits = vec![1u8; 3 * 1024 * 1024];
    assert!(upload(&w, &w.owner, &format!("project={project}"), "fits.bin", &fits).await.is_ok());
}
