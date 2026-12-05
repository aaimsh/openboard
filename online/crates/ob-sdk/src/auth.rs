//! Typed calls for getting a token: what the server is, first-time setup, sign-in, invites and
//! reset links. Everything else goes through [`Client::get`] and friends.
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::rest::{Client, SdkError};

/// `GET /meta`: answered without a token.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Meta {
    pub product: String,
    pub version: String,
    pub api: i64,
    pub set_up: bool,
    pub min_client_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRef {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub role: String,
}

/// What signing in, setting up, joining or using a reset link returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub token: String,
    pub user: User,
    pub workspaces: Vec<WorkspaceRef>,
}

/// `GET /me`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Me {
    pub user: User,
    pub workspaces: Vec<WorkspaceRef>,
}

/// `GET /invites/{token}`: who invited you, to what, as what, and to which projects.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InviteInfo {
    pub workspace_name: String,
    pub role: String,
    pub invited_by: String,
    /// The inviter's avatar colour.
    #[serde(default)]
    pub invited_by_color: String,
    /// In the sidebar's order.
    #[serde(default)]
    pub projects: Vec<InviteProjectInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InviteProjectInfo {
    pub name: String,
    /// `manager`, `editor` or `viewer`.
    pub role: String,
}

/// `GET /password-resets/{token}`: whose password the link sets.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResetInfo {
    pub name: String,
}

impl Client {
    pub async fn meta(&self) -> Result<Meta, SdkError> {
        self.get("/meta").await
    }

    pub async fn me(&self) -> Result<Me, SdkError> {
        self.get("/me").await
    }

    /// Signs in. An empty `device` names the session by [`Client::with_device`].
    pub async fn login(&self, email: &str, password: &str, device: &str) -> Result<SignedIn, SdkError> {
        let device = if device.trim().is_empty() { self.device() } else { device };
        self.post("/auth/login", &json!({ "email": email, "password": password, "device": device })).await
    }

    pub async fn logout(&self) -> Result<(), SdkError> {
        self.send_raw(reqwest::Method::POST, "/auth/logout", None).await.map(|_| ())
    }

    pub async fn setup(
        &self,
        setup_token: &str,
        workspace_name: &str,
        name: &str,
        email: &str,
        password: &str,
    ) -> Result<SignedIn, SdkError> {
        let body = json!({
            "setup_token": setup_token, "workspace_name": workspace_name,
            "name": name, "email": email, "password": password, "device": self.device(),
        });
        self.post("/setup", &body).await
    }

    pub async fn invite(&self, token: &str) -> Result<InviteInfo, SdkError> {
        self.get(&format!("/invites/{}", path_part(token))).await
    }

    pub async fn accept_invite(
        &self,
        token: &str,
        name: &str,
        email: &str,
        password: &str,
    ) -> Result<SignedIn, SdkError> {
        let body = json!({ "name": name, "email": email, "password": password, "device": self.device() });
        self.post(&format!("/invites/{}/accept", path_part(token)), &body).await
    }

    pub async fn reset_info(&self, token: &str) -> Result<ResetInfo, SdkError> {
        self.get(&format!("/password-resets/{}", path_part(token))).await
    }

    pub async fn use_reset(&self, token: &str, password: &str) -> Result<SignedIn, SdkError> {
        let body = json!({ "password": password, "device": self.device() });
        self.post(&format!("/password-resets/{}", path_part(token)), &body).await
    }
}

/// A token as one path segment: anything but URL-safe characters is dropped, so a pasted link
/// can't reach another route.
fn path_part(token: &str) -> String {
    token.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect()
}

/// The token in a pasted invite or reset link (`https://host/join#TOKEN`, `.../join#reset-TOKEN`)
/// or a bare token. Returns the server address too when the link has one.
pub fn parse_link(text: &str) -> Option<(Option<String>, LinkToken)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (server, fragment) = match text.split_once('#') {
        Some((url, fragment)) => {
            let base = url.trim_end_matches('/').trim_end_matches("/join").trim_end_matches('/');
            let server = (base.starts_with("http://") || base.starts_with("https://")).then(|| base.to_string());
            (server, fragment)
        }
        None if text.contains("://") => return None,
        None => (None, text),
    };
    let token = match fragment.strip_prefix("reset-") {
        Some(t) => LinkToken::Reset(path_part(t)),
        None => LinkToken::Invite(path_part(fragment)),
    };
    match &token {
        LinkToken::Invite(t) | LinkToken::Reset(t) if t.is_empty() => None,
        _ => Some((server, token)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkToken {
    Invite(String),
    Reset(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_give_their_server_and_token() {
        assert_eq!(
            parse_link(" https://board.acme.test/join#k3Fz9Q "),
            Some((Some("https://board.acme.test".into()), LinkToken::Invite("k3Fz9Q".into())))
        );
        assert_eq!(
            parse_link("http://127.0.0.1:8787/join#reset-abc_1"),
            Some((Some("http://127.0.0.1:8787".into()), LinkToken::Reset("abc_1".into())))
        );
        assert_eq!(parse_link("k3Fz9Q"), Some((None, LinkToken::Invite("k3Fz9Q".into()))));
        assert_eq!(parse_link("https://board.acme.test/join"), None);
        assert_eq!(parse_link(""), None);
        assert_eq!(path_part("../me?x=1"), "mex1");
    }
}
