//! M5: docs. Pages in the workspace or in a project, nested, with autosaved text that names the
//! version it was based on, revisions, archiving, mentions, and who may see or change any of it.
mod common;

use common::{World, id};
use ob_sdk::{Client, SdkError};
use ob_shared::access::{Level, all_doc_combinations, doc_level};
use ob_shared::chat::{doc_mention, person_mention};
use ob_shared::docs::MAX_DOC_BYTES;
use ob_shared::records::{
    ChannelBundle, ChannelRecord, DocRecord, MessageRecord, ProjectBundle, RevisionNote, RevisionRecord, Snapshot,
};
use ob_shared::replica::{Applied, add_bundle, add_channel_bundle, apply};
use ob_shared::wire::EventEnvelope;
use serde_json::{Value, json};
use uuid::Uuid;

async fn snapshot(w: &World, client: &Client) -> Snapshot {
    client.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap()
}

async fn try_page(w: &World, client: &Client, body: Value) -> Result<DocRecord, SdkError> {
    client.post(&format!("/workspaces/{}/docs", w.ws), &body).await
}

async fn page(w: &World, client: &Client, body: Value) -> DocRecord {
    try_page(w, client, body).await.unwrap()
}

async fn save(client: &Client, doc: &DocRecord, content: &str) -> Result<DocRecord, SdkError> {
    client.put(&format!("/docs/{}/content", doc.id), &json!({ "base_version": doc.version, "content": content })).await
}

async fn get(client: &Client, doc: Uuid) -> Result<DocRecord, SdkError> {
    client.get(&format!("/docs/{doc}")).await
}

async fn act(client: &Client, doc: Uuid, action: &str) -> Result<DocRecord, SdkError> {
    client.post(&format!("/docs/{doc}/{action}"), &json!({})).await
}

async fn move_to(client: &Client, doc: Uuid, body: Value) -> Result<DocRecord, SdkError> {
    client.post(&format!("/docs/{doc}/move"), &body).await
}

async fn revisions(client: &Client, doc: Uuid) -> Vec<RevisionRecord> {
    client.get(&format!("/docs/{doc}/revisions")).await.unwrap()
}

async fn search(w: &World, client: &Client, q: &str) -> Value {
    client.get(&format!("/workspaces/{}/search?q={}", w.ws, q.replace(' ', "%20"))).await.unwrap()
}

fn found_pages(results: &Value) -> Vec<String> {
    results["docs"].as_array().unwrap().iter().map(|d| d["title"].as_str().unwrap().to_string()).collect()
}

async fn events_after(w: &World, client: &Client, after: i64) -> Vec<EventEnvelope> {
    let page: Value = client.get(&format!("/workspaces/{}/events?after={after}", w.ws)).await.unwrap();
    serde_json::from_value(page["events"].clone()).unwrap()
}

/// The titles of the pages in a snapshot, sorted.
fn titles(snap: &Snapshot) -> Vec<String> {
    let mut titles: Vec<String> = snap.docs.values().map(|d| d.title.clone()).collect();
    titles.sort();
    titles
}

fn refused(result: Result<DocRecord, SdkError>, status: u16, message: &str) {
    let err = result.expect_err("refused");
    assert_eq!(err.status(), Some(status), "{err:?}");
    if !message.is_empty() {
        assert_eq!(err.to_string(), message);
    }
}

/// Sets who holds a page's lease, as the live connection would (tests/live.rs drives it for real).
async fn hold(w: &World, doc: Uuid, user: Uuid, seconds: i64) {
    sqlx::query("UPDATE doc SET editing_user_id = $2, editing_until = now() + make_interval(secs => $3) WHERE id = $1")
        .bind(doc)
        .bind(user)
        .bind(seconds as f64)
        .execute(w.server.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn sql_and_rust_page_levels_agree_on_every_combination() {
    let w = World::new().await;
    let combos = all_doc_combinations();
    assert_eq!(combos.len(), 4 * 2 * 5 * 2 * 2);
    for (role, deactivated, facts) in combos {
        let sql: String = sqlx::query_scalar("SELECT ob_doc_level($1, $2, $3, $4, $5, $6)")
            .bind(role.as_str())
            .bind(deactivated)
            .bind(facts.project.is_some())
            .bind(facts.project.unwrap_or(Level::None).as_str())
            .bind(facts.project_archived)
            .bind(facts.archived)
            .fetch_one(w.server.pool())
            .await
            .unwrap();
        assert_eq!(sql, doc_level(role, deactivated, facts).as_str(), "{role:?} {deactivated} {facts:?}");
    }
}

#[tokio::test]
async fn guests_never_see_workspace_pages_and_project_pages_follow_the_project() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    let start = snapshot(&w, &w.owner).await.head_seq;

    let handbook = page(&w, &member, json!({ "title": "Team handbook", "content": "How we work" })).await;
    assert_eq!((handbook.project_id, handbook.version, handbook.created_by), (None, 1, Some(member_id)));
    let plan = page(&w, &w.owner, json!({ "project_id": web, "title": "Launch plan", "content": "خطة الإطلاق" })).await;
    assert_eq!(plan.project_id, Some(web));

    // The guest: the project's page to read, nothing of the workspace's.
    assert_eq!(titles(&snapshot(&w, &guest).await), vec!["Launch plan"]);
    refused(get(&guest, handbook.id).await, 404, "");
    assert_eq!(get(&guest, plan.id).await.unwrap().content, "خطة الإطلاق");
    refused(save(&guest, &plan, "mine now").await, 403, "You can read this page but not change it.");
    refused(try_page(&w, &guest, json!({ "title": "Notes" })).await, 403, "Guests can't make workspace pages.");
    refused(
        try_page(&w, &guest, json!({ "project_id": web, "title": "Notes" })).await,
        403,
        "You can view this project but not change it.",
    );
    assert!(found_pages(&search(&w, &guest, "handbook").await).is_empty());
    assert_eq!(found_pages(&search(&w, &guest, "الإطلاق").await), vec!["Launch plan"]);
    let guest_kinds: Vec<(String, Option<Uuid>)> = events_after(&w, &guest, start)
        .await
        .into_iter()
        .filter(|e| e.kind.starts_with("doc."))
        .map(|e| (e.kind, e.data["id"].as_str().map(|s| s.parse().unwrap())))
        .collect();
    assert_eq!(guest_kinds, vec![("doc.created".to_string(), Some(plan.id))], "only the project page's event");

    // The member: the workspace's pages, not the private project's.
    assert_eq!(titles(&snapshot(&w, &member).await), vec!["Team handbook"]);
    refused(get(&member, plan.id).await, 404, "");
    refused(save(&member, &plan, "x").await, 404, "");
    assert!(events_after(&w, &member, start).await.iter().all(|e| e.data["id"] != json!(plan.id)));
    assert_eq!(save(&member, &handbook, "How we work, in short").await.unwrap().version, 2);
    // The owner edits workspace pages too.
    let handbook = get(&w.owner, handbook.id).await.unwrap();
    assert_eq!(save(&w.owner, &handbook, "Edited by the owner").await.unwrap().version, 3);

    // An editor on the project edits its pages and makes new ones.
    w.owner
        .put::<_, Value>(&format!("/projects/{web}/members/{guest_id}"), &json!({ "role": "editor" }))
        .await
        .unwrap();
    assert_eq!(save(&guest, &plan, "خطة الإطلاق، محدثة").await.unwrap().version, 2);
    page(&w, &guest, json!({ "project_id": web, "title": "Guest notes" })).await;
    // Off the project, none of its pages.
    w.owner.delete(&format!("/projects/{web}/members/{guest_id}")).await.unwrap();
    let left = snapshot(&w, &guest).await;
    assert!(left.docs.is_empty(), "{:?}", titles(&left));
    refused(get(&guest, plan.id).await, 404, "");
}

#[tokio::test]
async fn a_new_page_is_untitled_and_empty_unless_told_and_titles_are_one_line() {
    let w = World::new().await;
    let blank = page(&w, &w.owner, json!({})).await;
    assert_eq!((blank.title.as_str(), blank.content.as_str(), blank.version), ("Untitled", "", 1));
    let err = try_page(&w, &w.owner, json!({ "title": "   " })).await.unwrap_err();
    assert_eq!((err.status(), err.to_string().as_str()), (Some(422), "A page needs a title."));
    let renamed: DocRecord =
        w.owner.patch(&format!("/docs/{}", blank.id), &json!({ "title": " Roadmap\n2027 " })).await.unwrap();
    assert_eq!((renamed.title.as_str(), renamed.version), ("Roadmap 2027", 1), "a rename keeps the text's version");
    // Making the same page twice (a retry) answers the first; someone else's id is refused.
    let id = Uuid::new_v4();
    let first = page(&w, &w.owner, json!({ "id": id, "title": "Once" })).await;
    let again = page(&w, &w.owner, json!({ "id": id, "title": "Once" })).await;
    assert_eq!(first, again);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    refused(try_page(&w, &member, json!({ "id": id, "title": "Mine" })).await, 409, "That id is already used.");
    assert_eq!(snapshot(&w, &w.owner).await.docs.len(), 2);
}

#[tokio::test]
async fn archived_pages_and_the_pages_of_archived_projects_are_read_only() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let plan = page(&w, &member, json!({ "project_id": web, "title": "Launch plan" })).await;
    let handbook = page(&w, &member, json!({ "title": "Handbook" })).await;

    let archived = act(&member, handbook.id, "archive").await.unwrap();
    assert!(archived.archived_at.is_some());
    refused(save(&member, &archived, "x").await, 403, "This page is archived. Restore it to change it.");
    refused(
        member.patch(&format!("/docs/{}", handbook.id), &json!({ "title": "New" })).await,
        403,
        "This page is archived. Restore it to change it.",
    );
    // Still there to read, and found by nobody's search.
    assert_eq!(get(&member, handbook.id).await.unwrap().title, "Handbook");
    assert!(found_pages(&search(&w, &member, "handbook").await).is_empty());
    let restored = act(&member, handbook.id, "restore").await.unwrap();
    assert!(restored.archived_at.is_none());
    assert_eq!(save(&member, &restored, "Back").await.unwrap().version, 2);

    w.owner.post::<_, Value>(&format!("/projects/{web}/archive"), &json!({})).await.unwrap();
    let msg = "This project is archived, so its pages are read-only.";
    refused(save(&member, &plan, "x").await, 403, msg);
    refused(try_page(&w, &member, json!({ "project_id": web, "title": "More" })).await, 403, msg);
    refused(act(&member, plan.id, "archive").await, 403, msg);
    refused(act(&w.owner, plan.id, "archive").await, 403, msg);
    assert_eq!(get(&member, plan.id).await.unwrap().title, "Launch plan", "still readable");
    w.owner.post::<_, Value>(&format!("/projects/{web}/unarchive"), &json!({})).await.unwrap();
    assert_eq!(save(&member, &plan, "Live again").await.unwrap().version, 2);
}

#[tokio::test]
async fn a_page_goes_under_a_page_of_its_place_and_never_below_itself() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let a = page(&w, &w.owner, json!({ "title": "A" })).await;
    let b = page(&w, &w.owner, json!({ "title": "B", "parent_id": a.id })).await;
    let c = page(&w, &w.owner, json!({ "title": "C", "parent_id": b.id })).await;
    let p = page(&w, &w.owner, json!({ "project_id": web, "title": "P" })).await;
    assert_eq!(b.parent_id, Some(a.id));

    let below = "A page can't go under itself or a page below it.";
    refused(move_to(&w.owner, a.id, json!({ "parent_id": c.id })).await, 422, below);
    refused(move_to(&w.owner, a.id, json!({ "parent_id": a.id })).await, 422, below);
    refused(move_to(&w.owner, b.id, json!({ "parent_id": c.id })).await, 422, below);
    let place = "A page goes under a page of the same place.";
    refused(move_to(&w.owner, a.id, json!({ "parent_id": p.id })).await, 422, place);
    refused(move_to(&w.owner, p.id, json!({ "parent_id": a.id })).await, 422, place);
    refused(try_page(&w, &w.owner, json!({ "project_id": web, "title": "X", "parent_id": a.id })).await, 422, place);
    // The database holds the same line.
    let sneaky =
        sqlx::query("UPDATE doc SET parent_id = $2 WHERE id = $1").bind(p.id).bind(a.id).execute(w.server.pool()).await;
    assert!(sneaky.is_err(), "a parent in another place");

    // Up the tree is fine; at the top, after or before another page.
    let c = move_to(&w.owner, c.id, json!({ "parent_id": null, "before": a.id })).await.unwrap();
    assert_eq!(c.parent_id, None);
    let d = page(&w, &w.owner, json!({ "title": "D", "after": a.id })).await;
    let snap = snapshot(&w, &w.owner).await;
    let tree: Vec<(usize, String)> = ob_shared::docs::tree(&snap.docs, None, false)
        .into_iter()
        .map(|(depth, id)| (depth, snap.docs[&id].title.clone()))
        .collect();
    let expect = [(0, "C"), (0, "A"), (1, "B"), (0, "D")];
    assert_eq!(tree, expect.iter().map(|(d, t)| (*d, t.to_string())).collect::<Vec<_>>());
    // Under an archived page, nothing new.
    act(&w.owner, d.id, "archive").await.unwrap();
    refused(
        try_page(&w, &w.owner, json!({ "title": "E", "parent_id": d.id })).await,
        403,
        "This page is archived. Restore it to change it.",
    );
}

#[tokio::test]
async fn archiving_takes_the_pages_below_and_restoring_brings_back_those_archived_with_it() {
    let w = World::new().await;
    let a = page(&w, &w.owner, json!({ "title": "A" })).await;
    let b = page(&w, &w.owner, json!({ "title": "B", "parent_id": a.id })).await;
    let c = page(&w, &w.owner, json!({ "title": "C", "parent_id": b.id })).await;
    let d = page(&w, &w.owner, json!({ "title": "D", "parent_id": b.id })).await;

    // D first, on its own; then B with C under it.
    act(&w.owner, d.id, "archive").await.unwrap();
    act(&w.owner, b.id, "archive").await.unwrap();
    let snap = snapshot(&w, &w.owner).await;
    let archived: Vec<&str> = {
        let mut v: Vec<&str> =
            snap.docs.values().filter(|x| x.archived_at.is_some()).map(|x| x.title.as_str()).collect();
        v.sort();
        v
    };
    assert_eq!(archived, vec!["B", "C", "D"]);
    // Archiving again changes nothing.
    let again = act(&w.owner, b.id, "archive").await.unwrap();
    assert_eq!(again.archived_at, snap.docs[&b.id].archived_at);

    // Restoring B brings back C, archived with it, not D, archived before.
    act(&w.owner, b.id, "restore").await.unwrap();
    let snap = snapshot(&w, &w.owner).await;
    assert!(snap.docs[&b.id].archived_at.is_none() && snap.docs[&c.id].archived_at.is_none());
    assert!(snap.docs[&d.id].archived_at.is_some());
    // D comes back under B, which is live again.
    assert_eq!(act(&w.owner, d.id, "restore").await.unwrap().parent_id, Some(b.id));

    // A page whose parent is still archived comes back at the top.
    act(&w.owner, c.id, "archive").await.unwrap();
    act(&w.owner, a.id, "archive").await.unwrap();
    let c = act(&w.owner, c.id, "restore").await.unwrap();
    assert_eq!((c.parent_id, c.archived_at), (None, None));
    let snap = snapshot(&w, &w.owner).await;
    assert!(snap.docs[&a.id].archived_at.is_some() && snap.docs[&b.id].archived_at.is_some());
}

#[tokio::test]
async fn a_page_is_deleted_for_good_only_once_archived_and_without_pages_under_it() {
    let w = World::new().await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let a = page(&w, &member, json!({ "title": "A" })).await;
    let b = page(&w, &member, json!({ "title": "B", "parent_id": a.id })).await;
    save(&member, &b, "text").await.unwrap();
    let err = member.delete(&format!("/docs/{}", a.id)).await.unwrap_err();
    assert_eq!((err.status(), err.to_string().as_str()), (Some(422), "Archive a page before deleting it."));
    act(&member, a.id, "archive").await.unwrap();
    let err = member.delete(&format!("/docs/{}", a.id)).await.unwrap_err();
    assert_eq!((err.status(), err.to_string().as_str()), (Some(422), "Move or delete the pages under it first."));
    let start = snapshot(&w, &member).await.head_seq;
    member.delete(&format!("/docs/{}", b.id)).await.unwrap();
    member.delete(&format!("/docs/{}", a.id)).await.unwrap();
    assert!(snapshot(&w, &member).await.docs.is_empty());
    let kinds: Vec<String> = events_after(&w, &member, start).await.into_iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec!["doc.deleted", "doc.deleted"]);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM doc_revision").fetch_one(w.server.pool()).await.unwrap();
    assert_eq!(left, 0, "its revisions go with it");
}

#[tokio::test]
async fn a_save_names_the_version_it_was_based_on_and_a_conflict_changes_nothing() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "title": "Plan", "content": "one" })).await;

    let mine = save(&w.owner, &doc, "one\ntwo").await.unwrap();
    assert_eq!((mine.version, mine.content.as_str(), mine.updated_by), (2, "one\ntwo", Some(w.owner_id)));
    // The member's change was based on version 1: refused, with the page as it is.
    let err = save(&member, &doc, "one\nthree").await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(409), Some("conflict")));
    assert_eq!(err.to_string(), "Someone saved this page while your change was on its way.");
    let details = err.details().unwrap();
    assert_eq!(details["content"], "one\ntwo");
    assert_eq!(details["version"], 2);
    assert_eq!(details["user_id"], json!(w.owner_id));
    assert_eq!(get(&w.owner, doc.id).await.unwrap(), mine, "nothing changed");
    // Saved again on the newer version, it goes through.
    let merged = save(&member, &mine, "one\ntwo\nthree").await.unwrap();
    assert_eq!((merged.version, merged.updated_by), (3, Some(member_id)));
    // The same text again is no new version; Windows line ends are made plain.
    assert_eq!(save(&member, &merged, "one\r\ntwo\r\nthree").await.unwrap(), merged);
    // At most 256 KB.
    let err = save(&member, &merged, &"ب".repeat(MAX_DOC_BYTES / 2 + 1)).await.unwrap_err();
    assert_eq!((err.status(), err.to_string().as_str()), (Some(422), "A page holds at most 256 KB of text."));
    assert!(save(&member, &merged, &"a".repeat(MAX_DOC_BYTES)).await.is_ok());
}

#[tokio::test]
async fn while_someone_holds_the_lease_only_they_can_save() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "project_id": web, "title": "Plan", "content": "one" })).await;

    hold(&w, doc.id, member_id, 30).await;
    let err = save(&w.owner, &doc, "owner's").await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(409), Some("editing")));
    assert_eq!(err.to_string(), "Mia Member is editing this page.");
    assert_eq!(err.details().unwrap()["user_id"], json!(member_id));
    assert_eq!(err.details().unwrap()["content"], "one");
    // The holder saves; the lease runs on from that save.
    let saved = save(&member, &doc, "member's").await.unwrap();
    let until: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT editing_until FROM doc WHERE id = $1")
        .bind(doc.id)
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert!(until > chrono::Utc::now() + chrono::Duration::seconds(25), "renewed by the save");
    // Restoring a revision is refused too while someone else edits.
    let first = revisions(&w.owner, doc.id).await.last().unwrap().id;
    let err = w
        .owner
        .post::<_, DocRecord>(&format!("/docs/{}/revisions/{first}/restore", doc.id), &json!({}))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some("editing"));

    // A lease past its time holds nothing.
    hold(&w, doc.id, member_id, -1).await;
    let saved = save(&w.owner, &saved, "owner's").await.unwrap();
    // Nor does the lease of someone who can no longer edit the page.
    hold(&w, doc.id, member_id, 30).await;
    w.owner.patch::<_, Value>(&format!("/projects/{web}"), &json!({ "visibility": "private" })).await.unwrap();
    assert_eq!(save(&w.owner, &saved, "owner's again").await.unwrap().version, saved.version + 1);
    // Leases are in the snapshot while they last.
    hold(&w, doc.id, w.owner_id, 30).await;
    let snap = snapshot(&w, &w.owner).await;
    assert_eq!(snap.leases[&doc.id].user_id, w.owner_id);
    let bundle: ProjectBundle = w.owner.get(&format!("/projects/{web}/snapshot")).await.unwrap();
    assert_eq!(bundle.leases.len(), 1);
    assert_eq!(bundle.docs.len(), 1);
}

#[tokio::test]
async fn saves_by_one_person_within_five_minutes_are_one_revision_and_restoring_adds_one() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "title": "Plan", "content": "v1" })).await;
    let shape = |revs: &[RevisionRecord]| -> Vec<(RevisionNote, i64, String, Option<Uuid>)> {
        revs.iter().map(|r| (r.note, r.version, r.content.clone(), r.actor_id)).collect()
    };
    let owner = Some(w.owner_id);
    assert_eq!(shape(&revisions(&w.owner, doc.id).await), vec![(RevisionNote::Created, 1, "v1".into(), owner)]);

    // The maker's first minutes are one revision, holding the text after the last save.
    let doc = save(&w.owner, &doc, "v2").await.unwrap();
    let doc = save(&w.owner, &doc, "v3").await.unwrap();
    assert_eq!(shape(&revisions(&w.owner, doc.id).await), vec![(RevisionNote::Created, 3, "v3".into(), owner)]);
    // Someone else's save is a new one.
    let doc = save(&member, &doc, "v4").await.unwrap();
    let revs = revisions(&w.owner, doc.id).await;
    assert_eq!(shape(&revs)[0], (RevisionNote::Edited, 4, "v4".into(), Some(member_id)));
    assert_eq!(revs.len(), 2);
    // Five minutes after one's last, a new one.
    sqlx::query("UPDATE doc_revision SET at = at - interval '5 minutes' WHERE doc_id = $1")
        .bind(doc.id)
        .execute(w.server.pool())
        .await
        .unwrap();
    let doc = save(&member, &doc, "v5").await.unwrap();
    assert_eq!(revisions(&w.owner, doc.id).await.len(), 3);

    // Restoring the first: its text as a new version, with a revision of its own; nothing lost.
    let created = revisions(&w.owner, doc.id).await.last().unwrap().id;
    let back: DocRecord = member
        .post(&format!("/docs/{}/revisions/{created}/restore", doc.id), &json!({ "base_version": doc.version }))
        .await
        .unwrap();
    assert_eq!((back.version, back.content.as_str()), (6, "v3"));
    let revs = shape(&revisions(&w.owner, doc.id).await);
    assert_eq!(revs[0], (RevisionNote::Restored, 6, "v3".into(), Some(member_id)));
    assert_eq!(revs[1], (RevisionNote::Edited, 5, "v5".into(), Some(member_id)), "the text it replaced stays");
    // A save right after doesn't change what was restored.
    let after = save(&member, &back, "v3 and more").await.unwrap();
    let revs = shape(&revisions(&w.owner, doc.id).await);
    assert_eq!(revs.len(), 5);
    assert_eq!(revs[0], (RevisionNote::Edited, 7, "v3 and more".into(), Some(member_id)));
    // A restore based on an older version is a conflict; a revision of another page is not found.
    let err = member
        .post::<_, DocRecord>(&format!("/docs/{}/revisions/{created}/restore", doc.id), &json!({ "base_version": 6 }))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Some("conflict"));
    let other = page(&w, &w.owner, json!({ "title": "Other" })).await;
    let err = member
        .post::<_, DocRecord>(&format!("/docs/{}/revisions/{created}/restore", other.id), &json!({}))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(404));
    assert_eq!(get(&member, doc.id).await.unwrap(), after);
}

#[tokio::test]
async fn messages_that_mention_a_page_are_listed_for_people_who_can_see_both() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, _) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let plan = page(&w, &w.owner, json!({ "project_id": web, "title": "Launch plan" })).await;
    let handbook = page(&w, &w.owner, json!({ "title": "Handbook" })).await;
    let general: ChannelRecord = w
        .owner
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": "public", "name": "general" }))
        .await
        .unwrap();
    let snap = snapshot(&w, &w.owner).await;
    let web_channel = snap.channels.values().find(|c| c.project_id == Some(web)).unwrap().id;
    let post = |client: &Client, channel: Uuid, body: String| {
        let client = client.clone();
        async move {
            client.post::<_, MessageRecord>(&format!("/channels/{channel}/messages"), &json!({ "body": body })).await
        }
    };
    post(&w.owner, general.id, format!("Read {}", doc_mention(handbook.id, "Handbook"))).await.unwrap();
    let in_web =
        post(&w.owner, web_channel, format!("See {} please", doc_mention(plan.id, "Launch plan"))).await.unwrap();
    post(
        &w.owner,
        general.id,
        format!("{} also {}", person_mention(member_id, "Mia"), doc_mention(plan.id, "Launch plan")),
    )
    .await
    .unwrap();
    // Text that only looks like a mention is not one.
    post(&w.owner, general.id, format!("`(doc:{})`", plan.id)).await.unwrap();

    let mentions = |client: &Client, doc: Uuid| {
        let client = client.clone();
        async move { client.get::<Vec<MessageRecord>>(&format!("/docs/{doc}/mentions")).await }
    };
    let seen: Vec<String> = mentions(&w.owner, plan.id).await.unwrap().into_iter().map(|m| m.body).collect();
    assert_eq!(seen.len(), 2, "{seen:?}");
    // The guest sees the project's channel, not #general.
    let seen = mentions(&guest, plan.id).await.unwrap();
    assert_eq!(seen.iter().map(|m| m.id).collect::<Vec<_>>(), vec![in_web.id]);
    // The member can't see the page at all.
    assert_eq!(mentions(&member, plan.id).await.unwrap_err().status(), Some(404));
    assert_eq!(mentions(&member, handbook.id).await.unwrap().len(), 1);
    // A message naming a page shows its title when read; searching finds the page by its text.
    let doc = save(&w.owner, &plan, &format!("Ask {} first", person_mention(member_id, "Mia Member"))).await;
    assert!(doc.is_ok());
    assert_eq!(found_pages(&search(&w, &guest, "mia first").await), vec!["Launch plan"], "mentions by name");
    assert!(found_pages(&search(&w, &guest, "user").await).is_empty(), "not by the markup");
}

#[tokio::test]
async fn search_puts_title_matches_first() {
    let w = World::new().await;
    let older = page(&w, &w.owner, json!({ "title": "Launch plan", "content": "dates" })).await;
    page(&w, &w.owner, json!({ "title": "Notes", "content": "about the launch" })).await;
    page(&w, &w.owner, json!({ "title": "Other", "content": "nothing here" })).await;
    let titles = found_pages(&search(&w, &w.owner, "LAUNCH").await);
    assert_eq!(titles, vec!["Launch plan", "Notes"]);
    // The more recently changed first among text matches.
    let newer = page(&w, &w.owner, json!({ "title": "Later", "content": "launch day" })).await;
    let titles = found_pages(&search(&w, &w.owner, "launch").await);
    assert_eq!(titles, vec!["Launch plan", "Later", "Notes"]);
    save(&w.owner, &older, "dates").await.unwrap();
    let _ = newer;
}

/// What a client does with events: apply them, fetching a project's or a channel's bundle when
/// let in, and reloading when told to.
async fn catch_up(w: &World, client: &Client, snap: &mut Snapshot) {
    'pages: loop {
        let page: Value = client.get(&format!("/workspaces/{}/events?after={}", w.ws, snap.head_seq)).await.unwrap();
        let events: Vec<EventEnvelope> = serde_json::from_value(page["events"].clone()).unwrap();
        for ev in &events {
            match apply(snap, ev) {
                Applied::Done | Applied::Ignored => {}
                Applied::NeedsProject(project) => {
                    let bundle: ProjectBundle = client.get(&format!("/projects/{project}/snapshot")).await.unwrap();
                    add_bundle(snap, bundle);
                }
                Applied::NeedsChannel(channel) => {
                    let bundle: ChannelBundle = client.get(&format!("/channels/{channel}")).await.unwrap();
                    add_channel_bundle(snap, bundle);
                }
                Applied::NeedsResync => {
                    *snap = snapshot(w, client).await;
                    continue 'pages;
                }
                other => panic!("{other:?} for {ev:?}"),
            }
        }
        snap.head_seq = page["head_seq"].as_i64().unwrap();
        return;
    }
}

#[tokio::test]
async fn snapshot_plus_page_events_equals_later_snapshot() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let app = id(&w.private_project(&w.owner, "App").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let viewers = [("owner", w.owner.clone()), ("member", member.clone()), ("guest", guest.clone())];
    let mut before = Vec::new();
    for (_, client) in &viewers {
        before.push(snapshot(&w, client).await);
    }

    let handbook = page(&w, &member, json!({ "title": "Handbook", "content": "كيف نعمل" })).await;
    let under = page(&w, &member, json!({ "title": "Onboarding", "parent_id": handbook.id })).await;
    save(&member, &under, "Day one").await.unwrap();
    let plan = page(&w, &guest, json!({ "project_id": web, "title": "Launch plan" })).await;
    let plan = save(&guest, &plan, "Dates").await.unwrap();
    save(&w.owner, &plan, "Dates, fixed").await.unwrap();
    let secret = page(&w, &w.owner, json!({ "project_id": app, "title": "App spec" })).await;
    w.owner.patch::<_, Value>(&format!("/docs/{}", handbook.id), &json!({ "title": "Team handbook" })).await.unwrap();
    move_to(&member, under.id, json!({ "parent_id": null })).await.unwrap();
    act(&member, handbook.id, "archive").await.unwrap();
    member.delete(&format!("/docs/{}", handbook.id)).await.unwrap();
    let gone = page(&w, &w.owner, json!({ "project_id": web, "title": "Draft" })).await;
    act(&w.owner, gone.id, "archive").await.unwrap();
    act(&w.owner, gone.id, "restore").await.unwrap();
    // The guest is let into App, with its page made before.
    w.owner
        .put::<_, Value>(&format!("/projects/{app}/members/{guest_id}"), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    save(&w.owner, &secret, "Spec text").await.unwrap();

    for ((who, client), mut snap) in viewers.iter().zip(before) {
        catch_up(&w, client, &mut snap).await;
        let after = snapshot(&w, client).await;
        assert_eq!(titles(&snap), titles(&after), "{who}: pages");
        assert_eq!(snap.docs, after.docs, "{who}: pages");
        assert_eq!(snap, after, "{who}");
    }
}
