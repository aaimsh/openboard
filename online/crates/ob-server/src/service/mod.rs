pub mod auth;
pub mod chat;
pub mod comments;
pub mod common;
pub mod docs;
pub mod files;
pub mod import;
pub mod invites;
pub mod members;
pub mod projects;
pub mod search;
pub mod structure;
pub mod tasks;
pub mod tokens;
pub mod workspace;

use axum::Router;
use axum::routing::{delete, get, post};

use crate::state::AppState;

/// Project, lane, label, module, task, pin, chat, page and API token routes.
pub fn routes(api: Router<AppState>) -> Router<AppState> {
    api.route("/workspaces/{ws}/projects", get(projects::list).post(projects::create))
        .route("/workspaces/{ws}/projects/suggest-key", get(projects::suggest_key))
        .route("/workspaces/{ws}/tasks/by-ref/{reference}", get(tasks::by_ref))
        .route("/workspaces/{ws}/pins", post(tasks::pin))
        .route("/workspaces/{ws}/search", get(search::search))
        .route("/workspaces/{ws}", get(workspace::get).patch(workspace::update))
        .route("/workspaces/{ws}/snapshot", get(workspace::snapshot))
        .route("/workspaces/{ws}/audit", get(workspace::audit_log))
        .route("/workspaces/{ws}/events", get(crate::realtime::ws::events))
        .route("/workspaces/{ws}/ws", get(crate::realtime::ws::connect))
        .route("/projects/{id}", get(projects::get).patch(projects::update).delete(projects::delete))
        .route("/projects/{id}/move", post(projects::move_project))
        .route("/projects/{id}/archive", post(projects::archive))
        .route("/projects/{id}/unarchive", post(projects::unarchive))
        .route("/projects/{id}/snapshot", get(projects::bundle))
        .route("/projects/{id}/members", get(projects::members))
        .route(
            "/projects/{id}/members/{user}",
            axum::routing::put(projects::set_member).delete(projects::remove_member),
        )
        .route("/projects/{id}/lanes", post(structure::create_lane))
        .route("/projects/{id}/labels", post(structure::create_label))
        .route("/projects/{id}/modules", post(structure::create_module))
        .route("/projects/{id}/tasks", get(tasks::list).post(tasks::create))
        .route("/projects/{id}/pins", get(tasks::pins))
        .route("/lanes/{id}", axum::routing::patch(structure::update_lane).delete(structure::delete_lane))
        .route("/lanes/{id}/move", post(structure::move_lane))
        .route("/labels/{id}", axum::routing::patch(structure::update_label).delete(structure::delete_label))
        .route("/labels/{id}/move", post(structure::move_label))
        .route("/modules/{id}", axum::routing::patch(structure::update_module).delete(structure::delete_module))
        .route("/modules/{id}/move", post(structure::move_module))
        .route("/tasks/{id}", get(tasks::get).patch(tasks::update).delete(tasks::delete))
        .route("/tasks/{id}/move", post(tasks::move_task))
        .route("/tasks/{id}/status", post(tasks::set_status))
        .route("/tasks/{id}/archive", post(tasks::archive))
        .route("/tasks/{id}/restore", post(tasks::restore))
        .route("/tasks/{id}/history", get(tasks::history))
        .route("/tasks/{id}/mentions", get(chat::task_mentions))
        .route("/tasks/{id}/comments", get(comments::list).post(comments::post))
        .route("/tasks/{id}/comment-mentions", get(comments::task_mentions))
        .route("/comments/{id}", axum::routing::patch(comments::edit).delete(comments::delete))
        .route("/files/{id}", get(files::download))
        .route("/files/{id}/info", get(files::info))
        .route("/files/{id}/{name}", get(files::download_named))
        .route("/pins/{id}", delete(tasks::unpin))
        .route("/pins/{id}/move", post(tasks::move_pin))
        .route("/workspaces/{ws}/channels", get(chat::list).post(chat::create))
        .route("/workspaces/{ws}/dms", post(chat::open_dm))
        .route("/channels/{id}", get(chat::get).patch(chat::update))
        .route("/channels/{id}/members", get(chat::members))
        .route("/channels/{id}/members/{user}", axum::routing::put(chat::add_member).delete(chat::remove_member))
        .route("/channels/{id}/messages", get(chat::messages).post(chat::post))
        .route("/channels/{id}/read", post(chat::read))
        .route("/messages/{id}", axum::routing::patch(chat::edit).delete(chat::delete))
        .route("/workspaces/{ws}/docs", post(docs::create))
        .route("/docs/{id}", get(docs::get).patch(docs::update).delete(docs::delete))
        .route("/docs/{id}/content", axum::routing::put(docs::save_content))
        .route("/docs/{id}/move", post(docs::move_doc))
        .route("/docs/{id}/archive", post(docs::archive))
        .route("/docs/{id}/restore", post(docs::restore))
        .route("/docs/{id}/revisions", get(docs::revisions))
        .route("/docs/{id}/revisions/{revision}/restore", post(docs::restore_revision))
        .route("/docs/{id}/mentions", get(docs::mentions))
        .route("/docs/{id}/comment-mentions", get(comments::doc_mentions))
        .route("/workspaces/{ws}/api-tokens", get(tokens::list).post(tokens::create))
        .route("/workspaces/{ws}/api-tokens/{id}", delete(tokens::revoke))
}
