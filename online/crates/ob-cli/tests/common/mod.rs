//! A server with an owner and the Mac app's test project: Website (WEB), with the labels Bug and
//! Design and the module Launch. Agents use API tokens that people make.
#![allow(dead_code)]
use ob_cli::agent::Agent;
use ob_sdk::Client;
use ob_server::testing::TestServer;
use serde_json::{Value, json};
use uuid::Uuid;

pub const PASSWORD: &str = "correct horse battery";

pub struct World {
    pub server: TestServer,
    pub owner: Client,
    pub owner_id: Uuid,
    pub ws: Uuid,
    /// The project Website, key WEB.
    pub web: Uuid,
}

pub fn id(v: &Value) -> Uuid {
    v["id"].as_str().unwrap_or_else(|| panic!("no id in {v}")).parse().unwrap()
}

impl World {
    pub async fn new() -> Self {
        let server = TestServer::start().await;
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
        let web: Value = owner
            .post(&format!("/workspaces/{ws}/projects"), &json!({ "name": "Website", "key": "WEB" }))
            .await
            .unwrap();
        let web = id(&web);
        for (name, color) in [("Bug", "red"), ("Design", "pink")] {
            let _: Value =
                owner.post(&format!("/projects/{web}/labels"), &json!({ "name": name, "color": color })).await.unwrap();
        }
        let _: Value = owner.post(&format!("/projects/{web}/modules"), &json!({ "name": "Launch" })).await.unwrap();
        Self { server, owner, owner_id, ws, web }
    }

    pub fn anon(&self) -> Client {
        Client::new(&self.server.base)
    }

    /// A token `client`'s person makes in the app: its secret and id.
    pub async fn token(&self, client: &Client, scope: &str) -> (String, Uuid) {
        let made: Value = client
            .post(&format!("/workspaces/{}/api-tokens", self.ws), &json!({ "name": "Agent", "scope": scope }))
            .await
            .unwrap();
        (made["secret"].as_str().unwrap().to_string(), id(&made["token"]))
    }

    /// An agent with a new token of `client`'s person.
    pub async fn agent(&self, client: &Client, scope: &str) -> Agent {
        Agent::new(&self.server.base, &self.token(client, scope).await.0)
    }

    pub async fn revoke(&self, client: &Client, token: Uuid) {
        client.delete(&format!("/workspaces/{}/api-tokens/{token}", self.ws)).await.unwrap();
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
}
