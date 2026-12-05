//! Helpers for the API tests: a server, an owner, and people who join by invite.
#![allow(dead_code)]
use ob_sdk::Client;
pub use ob_server::testing::TestServer;
use serde_json::{Value, json};
use uuid::Uuid;

pub const PASSWORD: &str = "correct horse battery";

pub struct World {
    pub server: TestServer,
    pub owner: Client,
    pub owner_id: Uuid,
    pub ws: Uuid,
}

pub fn id(v: &Value) -> Uuid {
    v["id"].as_str().unwrap_or_else(|| panic!("no id in {v}")).parse().unwrap()
}

impl World {
    pub async fn new() -> Self {
        Self::with(TestServer::start().await).await
    }

    pub async fn with(server: TestServer) -> Self {
        let anon = Client::new(&server.base);
        let signed: Value = anon
            .post(
                "/setup",
                &json!({
                    "setup_token": server.setup_token,
                    "workspace_name": "Team",
                    "name": "Olivia Owner",
                    "email": "owner@example.com",
                    "password": PASSWORD,
                }),
            )
            .await
            .unwrap();
        let owner = anon.with_token(signed["token"].as_str().unwrap());
        let ws = id(&signed["workspaces"][0]);
        let owner_id = id(&signed["user"]);
        Self { server, owner, owner_id, ws }
    }

    pub fn anon(&self) -> Client {
        Client::new(&self.server.base)
    }

    /// Someone joins through an invite made by the owner. Returns their client and id.
    pub async fn join(&self, name: &str, role: &str, projects: &[(Uuid, &str)]) -> (Client, Uuid) {
        let projects: Vec<Value> = projects.iter().map(|(p, r)| json!({ "project_id": p, "role": r })).collect();
        let invite: Value = self
            .owner
            .post(&format!("/workspaces/{}/invites", self.ws), &json!({ "role": role, "projects": projects }))
            .await
            .unwrap();
        let token = invite["token"].as_str().unwrap();
        let email = format!("{}@example.com", name.to_lowercase().replace(' ', "."));
        let signed: Value = self
            .anon()
            .post(&format!("/invites/{token}/accept"), &json!({ "name": name, "email": email, "password": PASSWORD }))
            .await
            .unwrap();
        (self.anon().with_token(signed["token"].as_str().unwrap()), id(&signed["user"]))
    }

    /// Signs in again (after a deactivation ended the person's sessions).
    pub async fn sign_in(&self, email: &str) -> Client {
        let signed: Value =
            self.anon().post("/auth/login", &json!({ "email": email, "password": PASSWORD })).await.unwrap();
        self.anon().with_token(signed["token"].as_str().unwrap())
    }

    pub async fn project(&self, client: &Client, name: &str) -> Value {
        client.post(&format!("/workspaces/{}/projects", self.ws), &json!({ "name": name })).await.unwrap()
    }

    pub async fn private_project(&self, client: &Client, name: &str) -> Value {
        client
            .post(&format!("/workspaces/{}/projects", self.ws), &json!({ "name": name, "visibility": "private" }))
            .await
            .unwrap()
    }

    pub async fn lanes(&self, client: &Client, project: Uuid) -> Vec<Value> {
        let bundle: Value = client.get(&format!("/projects/{project}/snapshot")).await.unwrap();
        bundle["lanes"].as_array().unwrap().clone()
    }

    pub async fn lane(&self, client: &Client, project: Uuid, status: &str) -> Uuid {
        let lanes = self.lanes(client, project).await;
        id(lanes.iter().find(|l| l["status"] == status).unwrap())
    }

    pub async fn task(&self, client: &Client, lane: Uuid, project: Uuid, title: &str) -> Value {
        client.post(&format!("/projects/{project}/tasks"), &json!({ "lane_id": lane, "title": title })).await.unwrap()
    }
}
