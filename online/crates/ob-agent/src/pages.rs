//! The tools for pages (Docs): list, read, search, create and change them, as the token's person.
//! Pages are Markdown. A page someone is editing in the app can't be saved until they stop (the
//! server says who); a page saved by someone else meanwhile is refused, and nothing is lost.
use chrono::Utc;
use ob_client::{docs, query};
use ob_shared::fold::fold;
use ob_shared::records::{DocRecord, Snapshot};
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::Api;
use crate::agent::{Agent, AgentError, Args, invalid, project_by_key};
use crate::chat::{search, with_mentions};

/// "WEB" for a project's page, "Workspace" for the workspace's.
pub(crate) fn place(snap: &Snapshot, doc: &DocRecord) -> String {
    match doc.project_id.and_then(|p| snap.projects.get(&p)) {
        Some(project) => project.key.clone(),
        None if doc.project_id.is_some() => "Project".into(),
        None => "Workspace".into(),
    }
}

fn person(snap: &Snapshot, id: Option<Uuid>) -> Option<&str> {
    id.and_then(|id| snap.people.get(&id)).map(|p| p.name.as_str())
}

fn page_json(snap: &Snapshot, doc: &DocRecord, full: bool) -> Value {
    let mut value = json!({
        "id": doc.id,
        "title": doc.title,
        "place": place(snap, doc),
        "updated_at": doc.updated_at,
        "updated_by": person(snap, doc.updated_by),
    });
    if let Some(parent) = doc.parent_id {
        value["parent_id"] = json!(parent);
    }
    if doc.archived_at.is_some() {
        value["archived"] = json!(true);
    }
    if let Some(editor) = docs::editor(snap, doc.id, Utc::now()).filter(|who| *who != snap.me) {
        value["being_edited_by"] = json!(person(snap, Some(editor)));
    }
    if full {
        value["path"] = json!(docs::crumbs(snap, doc));
        value["can_edit"] = json!(docs::can_edit(snap, doc.id));
        value["version"] = json!(doc.version);
        value["content"] = json!(doc.content);
    }
    value
}

/// A page by id, or by its title when only one page the person can see has it.
fn find_page<'a>(snap: &'a Snapshot, wanted: &str) -> Result<&'a DocRecord, AgentError> {
    let wanted = wanted.trim();
    if let Ok(id) = Uuid::parse_str(wanted) {
        return snap.docs.get(&id).ok_or_else(|| invalid(format!("No page {id}.")));
    }
    let named: Vec<&DocRecord> = {
        let exact: Vec<&DocRecord> =
            snap.docs.values().filter(|d| d.archived_at.is_none() && d.title.trim() == wanted).collect();
        if exact.is_empty() {
            let folded = fold(wanted);
            snap.docs.values().filter(|d| d.archived_at.is_none() && fold(d.title.trim()) == folded).collect()
        } else {
            exact
        }
    };
    match named[..] {
        [doc] => Ok(doc),
        [] => Err(invalid(format!("No page called '{wanted}'. Use list_pages or search_pages to find its id."))),
        _ => Err(invalid(format!(
            "More than one page is called '{wanted}': use an id ({}).",
            named.iter().map(|d| format!("{} in {}", d.id, place(snap, d))).collect::<Vec<_>>().join(", ")
        ))),
    }
}

/// `None` for the workspace's pages, else the project named.
fn place_id(snap: &Snapshot, wanted: &str) -> Result<Option<Uuid>, AgentError> {
    if wanted.trim().eq_ignore_ascii_case("workspace") {
        return Ok(None);
    }
    Ok(Some(project_by_key(snap, wanted)?.id))
}

impl<A: Api> Agent<A> {
    pub(crate) async fn list_pages(&self, args: &Args) -> Result<Value, AgentError> {
        let snap = self.snapshot().await?;
        let places: Vec<Option<Uuid>> = match args.text("project").filter(|p| !p.trim().is_empty()) {
            Some(wanted) => vec![place_id(&snap, &wanted)?],
            None => std::iter::once(None)
                .chain(query::projects(&snap).0.into_iter().map(|project| Some(project.id)))
                .collect(),
        };
        let mut pages = Vec::new();
        for project in places {
            if args.flag("archived") {
                pages.extend(docs::archived(&snap, project).into_iter().map(|doc| page_json(&snap, doc, false)));
            } else {
                for (depth, doc) in docs::tree(&snap, project) {
                    let mut value = page_json(&snap, doc, false);
                    value["depth"] = json!(depth);
                    pages.push(value);
                }
            }
        }
        Ok(json!(pages))
    }

    pub(crate) async fn get_page(&self, args: &Args) -> Result<Value, AgentError> {
        let wanted = args.required("id")?;
        let snap = self.snapshot().await?;
        Ok(page_json(&snap, find_page(&snap, &wanted)?, true))
    }

    pub(crate) async fn search_pages(&self, args: &Args) -> Result<Value, AgentError> {
        let found = search(self, args).await?;
        let snap = self.snapshot().await?;
        Ok(json!(found.docs.iter().map(|doc| page_json(&snap, doc, false)).collect::<Vec<_>>()))
    }

    pub(crate) async fn create_page(&self, args: &Args) -> Result<Value, AgentError> {
        let title = args.required("title")?;
        let snap = self.snapshot().await?;
        let parent = args.text("parent").filter(|p| !p.trim().is_empty()).map(|p| find_page(&snap, &p)).transpose()?;
        let project = match (parent, args.text("project").filter(|p| !p.trim().is_empty())) {
            (Some(parent), _) => parent.project_id,
            (None, Some(wanted)) => place_id(&snap, &wanted)?,
            (None, None) => None,
        };
        let ws = self.workspace().await?;
        let body = json!({
            "project_id": project,
            "parent_id": parent.map(|p| p.id),
            "title": title,
            "content": with_mentions(&snap, &args.text("content").unwrap_or_default()),
        });
        let doc: DocRecord = self.post(&format!("/workspaces/{ws}/docs"), &body).await?;
        let snap = self.snapshot().await?;
        Ok(page_json(&snap, snap.docs.get(&doc.id).unwrap_or(&doc), true))
    }

    pub(crate) async fn update_page(&self, args: &Args) -> Result<Value, AgentError> {
        let wanted = args.required("id")?;
        let snap = self.snapshot().await?;
        let id = find_page(&snap, &wanted)?.id;
        let title = args.text("title").filter(|t| !t.trim().is_empty());
        let content = args.text("content");
        let append = args.text("append").filter(|t| !t.trim().is_empty());
        if title.is_none() && content.is_none() && append.is_none() {
            return Err(invalid("Give a title, content or append to change the page."));
        }
        if let Some(title) = title {
            let _: DocRecord =
                self.send(Method::PATCH, &format!("/docs/{id}"), Some(&json!({ "title": title }))).await?;
        }
        if content.is_some() || append.is_some() {
            // The page as it is now, so a save made since the snapshot isn't overwritten unseen.
            let now: DocRecord = self.get(&format!("/docs/{id}")).await?;
            let mut text = content.unwrap_or_else(|| now.content.clone());
            if let Some(more) = append {
                text = if text.trim().is_empty() { more } else { format!("{}\n\n{}", text.trim_end(), more) };
            }
            let body = json!({ "base_version": now.version, "content": with_mentions(&snap, &text) });
            let _: DocRecord = self.send(Method::PUT, &format!("/docs/{id}/content"), Some(&body)).await?;
        }
        let snap = self.snapshot().await?;
        let doc = snap.docs.get(&id).ok_or_else(|| invalid(format!("No page {id}.")))?;
        Ok(page_json(&snap, doc, true))
    }
}
