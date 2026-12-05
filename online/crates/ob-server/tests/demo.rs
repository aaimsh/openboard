//! The demo workspace `scripts/try.sh` makes (`ob_sdk::demo`): the requirements prototype's people,
//! access, assignees, Arabic tasks, pins, chat and pages, made through the API. The expected values are
//! copied from the prototype (`prototype/data.js`), not from the demo's own tables.
mod common;

use std::collections::BTreeSet;

use chrono::NaiveDate;
use common::TestServer;
use ob_sdk::demo::{self, Filled, PASSWORD};
use ob_sdk::{Client, SdkError};
use ob_shared::chat::{doc_mention, person_mention};
use ob_shared::model::{ChannelKind, PinKind, Priority, ProjectRole, TaskKind, ThemeMode, Visibility, WorkspaceRole};
use ob_shared::records::{ChannelRecord, DocRecord, MessageRecord, RevisionRecord, Snapshot, TaskRecord};
use serde_json::{Value, json};
use uuid::Uuid;

const SAMPLE: &str = include_str!("../../../../samples/sample-data.json");

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

struct Seen {
    client: Client,
    ws: Uuid,
    s: Snapshot,
}

impl Seen {
    async fn sign_in(server: &TestServer, email: &str) -> Seen {
        let anon = Client::new(&server.base);
        let signed = anon.login(email, PASSWORD, "demo test").await.unwrap_or_else(|e| panic!("{email}: {e}"));
        let client = anon.with_token(signed.token);
        let ws = signed.workspaces[0].id;
        let s = client.get(&format!("/workspaces/{ws}/snapshot")).await.unwrap();
        Seen { client, ws, s }
    }

    fn keys(&self) -> Vec<&str> {
        let mut keys: Vec<&str> = self.s.projects.values().map(|p| p.key.as_str()).collect();
        keys.sort();
        keys
    }

    fn project(&self, key: &str) -> Uuid {
        self.s.projects.values().find(|p| p.key == key).unwrap_or_else(|| panic!("no {key}")).id
    }

    fn task(&self, reference: &str) -> &TaskRecord {
        let (key, number) = reference.split_once('-').unwrap();
        let project = self.project(key);
        let number: i64 = number.parse().unwrap();
        self.s.tasks.values().find(|t| t.project_id == project && t.number == number).unwrap()
    }

    fn reference(&self, t: &TaskRecord) -> String {
        format!("{}-{}", self.s.projects[&t.project_id].key, t.number)
    }

    fn person(&self, id: Option<Uuid>) -> Option<&str> {
        id.map(|id| self.s.people[&id].name.as_str())
    }

    fn lane(&self, t: &TaskRecord) -> &str {
        &self.s.lanes[&t.lane_id].name
    }

    fn labels(&self, t: &TaskRecord) -> Vec<&str> {
        t.label_ids.iter().map(|l| self.s.labels[l].name.as_str()).collect()
    }

    /// The task's place in its lane, from the top, counting tasks that aren't archived.
    fn place(&self, t: &TaskRecord) -> usize {
        let mut lane: Vec<&TaskRecord> =
            self.s.tasks.values().filter(|x| x.lane_id == t.lane_id && x.archived_at.is_none()).collect();
        lane.sort_by(|a, b| a.position.cmp(&b.position));
        lane.iter().position(|x| x.id == t.id).unwrap()
    }

    fn lane_len(&self, t: &TaskRecord) -> usize {
        self.s.tasks.values().filter(|x| x.lane_id == t.lane_id && x.archived_at.is_none()).count()
    }

    fn person_id(&self, name: &str) -> Uuid {
        self.s.people.values().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).id
    }

    /// A channel by its name, or a direct message by the other person's name.
    fn channel(&self, name: &str) -> &ChannelRecord {
        let dm_with = |c: &ChannelRecord| {
            let other = self.s.channel_members.iter().find(|m| m.channel_id == c.id && m.user_id != self.s.me);
            other.map(|m| self.s.people[&m.user_id].name.as_str())
        };
        self.s
            .channels
            .values()
            .find(|c| if c.kind == ChannelKind::Dm { dm_with(c) == Some(name) } else { c.name == name })
            .unwrap_or_else(|| panic!("no channel {name}"))
    }

    /// The channels this person sees, by name (direct messages by the other person's name).
    fn channel_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .s
            .channels
            .values()
            .map(|c| match c.kind {
                ChannelKind::Dm => {
                    let other = self.s.channel_members.iter().find(|m| m.channel_id == c.id && m.user_id != self.s.me);
                    format!("dm {}", other.map_or("?", |m| self.s.people[&m.user_id].name.as_str()))
                }
                _ => c.name.clone(),
            })
            .collect();
        names.sort();
        names
    }

    async fn messages(&self, channel: &str) -> Vec<MessageRecord> {
        let id = self.channel(channel).id;
        self.client.get(&format!("/channels/{id}/messages?limit=200")).await.unwrap()
    }

    /// Unread messages and, of those, the ones that mention this person.
    fn unread(&self, channel: &str) -> (i64, usize) {
        let r = &self.s.reads[&self.channel(channel).id];
        (r.unread, r.mentions.len())
    }

    fn page(&self, title: &str) -> &DocRecord {
        self.s.docs.values().find(|d| d.title == title).unwrap_or_else(|| panic!("no page {title}"))
    }

    /// The pages of a place (`None`: the workspace) as a tree: (depth, title), in order.
    fn page_tree(&self, project: Option<&str>) -> Vec<(usize, String)> {
        let project = project.map(|key| self.project(key));
        fn under(
            s: &Snapshot,
            project: Option<Uuid>,
            parent: Option<Uuid>,
            depth: usize,
            out: &mut Vec<(usize, String)>,
        ) {
            let mut here: Vec<&DocRecord> =
                s.docs.values().filter(|d| d.project_id == project && d.parent_id == parent).collect();
            here.sort_by(|a, b| a.position.cmp(&b.position));
            for d in here {
                out.push((depth, d.title.clone()));
                under(s, project, Some(d.id), depth + 1, out);
            }
        }
        let mut out = Vec::new();
        under(&self.s, project, None, 0, &mut out);
        out
    }

    async fn search(&self, q: &str) -> Vec<String> {
        let path = format!("/workspaces/{}/search?q={}", self.ws, urlencode(q));
        let found: Value = self.client.get(&path).await.unwrap();
        found["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let project: Uuid = t["project_id"].as_str().unwrap().parse().unwrap();
                format!("{}-{}", self.s.projects[&project].key, t["number"])
            })
            .collect()
    }
}

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[tokio::test]
async fn the_demo_workspace_is_the_prototypes() {
    let server = TestServer::start().await;
    // A month after the prototype's today, so the due dates must move.
    let today = day("2027-01-10");
    let filled = demo::fill(&server.base, &server.setup_token, SAMPLE, today).await.unwrap();
    assert_eq!(filled, Filled::Made);

    let maya = Seen::sign_in(&server, "maya@acme.test").await;
    assert_eq!(maya.s.workspace.name, "Acme Studio");

    // People, as in the prototype: every role, a deactivated member, an Arabic name.
    let mut people: Vec<(String, String, WorkspaceRole, String, bool)> = maya
        .s
        .people
        .values()
        .map(|p| (p.name.clone(), p.email.clone(), p.role, p.color.clone(), p.deactivated))
        .collect();
    people.sort_by(|a, b| a.1.cmp(&b.1));
    let expected = [
        ("Jonas Weber", "jonas@acme.test", WorkspaceRole::Member, "#e8590c", false),
        ("Lina Saleh", "lina@acme.test", WorkspaceRole::Member, "#0ca678", false),
        ("Maya Chen", "maya@acme.test", WorkspaceRole::Owner, "#7048e8", false),
        ("نورة العتيبي", "noura@client.test", WorkspaceRole::Guest, "#5c940d", false),
        ("Omar Haddad", "omar@acme.test", WorkspaceRole::Admin, "#1c7ed6", false),
        ("Rami Kassem", "rami@contractor.test", WorkspaceRole::Guest, "#c2255c", false),
        ("Tom Price", "tom@acme.test", WorkspaceRole::Member, "#868e96", true),
    ];
    let expected: Vec<(String, String, WorkspaceRole, String, bool)> =
        expected.iter().map(|(n, e, r, c, d)| (n.to_string(), e.to_string(), *r, c.to_string(), *d)).collect();
    assert_eq!(people, expected);

    // The sample's five projects and 56 tasks, plus the prototype's three.
    assert_eq!(maya.keys(), ["BLOG", "HOME", "JP", "OB", "WEB"]);
    assert_eq!(maya.s.tasks.len(), 59);
    let visibility = |key: &str| maya.s.projects[&maya.project(key)].visibility;
    assert_eq!(visibility("WEB"), Visibility::Private);
    assert_eq!(visibility("HOME"), Visibility::Private);
    for key in ["OB", "JP", "BLOG"] {
        assert_eq!(visibility(key), Visibility::Open, "{key}");
    }
    assert!(maya.s.projects[&maya.project("BLOG")].archived_at.is_some());

    // Project members, as the prototype's table.
    let mut members: Vec<(String, String, ProjectRole)> = maya
        .s
        .project_members
        .iter()
        .map(|m| (maya.s.projects[&m.project_id].key.clone(), maya.s.people[&m.user_id].name.clone(), m.role))
        .collect();
    members.sort();
    let expected = [
        ("HOME", "Jonas Weber", ProjectRole::Manager),
        ("HOME", "نورة العتيبي", ProjectRole::Viewer),
        ("JP", "Lina Saleh", ProjectRole::Viewer),
        ("OB", "Jonas Weber", ProjectRole::Manager),
        ("OB", "Lina Saleh", ProjectRole::Editor),
        ("OB", "Tom Price", ProjectRole::Editor),
        ("WEB", "Lina Saleh", ProjectRole::Manager),
        ("WEB", "Rami Kassem", ProjectRole::Editor),
    ];
    let expected: Vec<(String, String, ProjectRole)> =
        expected.iter().map(|(k, n, r)| (k.to_string(), n.to_string(), *r)).collect();
    assert_eq!(members, expected);

    // Assignees: the prototype's rotation, and nothing left with Tom.
    let assignee = |r: &str| maya.person(maya.task(r).assignee_id);
    assert_eq!(assignee("OB-1"), Some("Jonas Weber"));
    assert_eq!(assignee("OB-12"), Some("Omar Haddad"));
    assert_eq!(assignee("OB-16"), Some("Maya Chen"));
    assert_eq!(assignee("OB-22"), Some("Lina Saleh"));
    assert_eq!(assignee("WEB-9"), Some("Rami Kassem"));
    assert_eq!(assignee("WEB-4"), Some("Maya Chen"));
    assert_eq!(assignee("HOME-4"), Some("Jonas Weber"));
    assert_eq!(assignee("JP-7"), Some("Omar Haddad"));
    for r in ["OB-4", "OB-14", "OB-15", "OB-20", "WEB-8", "HOME-9", "JP-3", "BLOG-1"] {
        assert_eq!(assignee(r), None, "{r}");
    }
    let assigned = maya.s.tasks.values().filter(|t| t.assignee_id.is_some()).count();
    assert_eq!((assigned, 59 - assigned), (42, 17));

    // Due dates keep their distance from today: the prototype showed OB-7 due on its today
    // (2026-12-05) and WEB-9 the day after.
    assert_eq!(maya.task("OB-7").due_date, Some(today));
    assert_eq!(maya.task("WEB-9").due_date, Some(day("2027-01-11")));
    assert_eq!(maya.task("HOME-6").due_date, Some(day("2027-01-09")));
    assert_eq!(maya.task("OB-1").due_date, None);

    // The prototype's Arabic and mixed tasks, made by the people it names.
    let web14 = maya.task("WEB-14");
    assert_eq!(web14.title, "ترجمة صفحة «من نحن» إلى العربية");
    assert!(web14.notes.starts_with("نحتاج نسخة عربية من صفحة **من نحن** قبل الإطلاق."));
    assert!(web14.notes.ends_with("The English source is final; only the Arabic copy is open."));
    assert_eq!(maya.person(web14.created_by), Some("Lina Saleh"));
    assert_eq!(maya.person(web14.assignee_id), Some("Rami Kassem"));
    assert_eq!((web14.kind, web14.priority), (TaskKind::Task, Priority::High));
    assert_eq!(web14.due_date, Some(day("2027-01-14")));
    assert_eq!((maya.lane(web14), maya.place(web14)), ("In Progress", 0));
    assert_eq!(maya.labels(web14), ["Content"]);

    let web15 = maya.task("WEB-15");
    assert_eq!(web15.title, "إصلاح رابط WEB-12 في https://example.com/ar قبل ٢٠ ديسمبر");
    assert_eq!(maya.person(web15.created_by), Some("Rami Kassem"));
    assert_eq!(maya.person(web15.assignee_id), Some("Lina Saleh"));
    assert_eq!((web15.kind, web15.priority), (TaskKind::Bug, Priority::Medium));
    assert_eq!(web15.due_date, Some(day("2027-01-25")));
    assert_eq!((maya.lane(web15), maya.place(web15)), ("To Do", 0));
    assert_eq!(maya.labels(web15), ["Bug"]);

    let home13 = maya.task("HOME-13");
    assert_eq!(home13.title, "Order the زليج tiles for the bathroom wall");
    assert_eq!(maya.person(home13.created_by), Some("Jonas Weber"));
    assert_eq!(maya.person(home13.assignee_id), Some("Jonas Weber"));
    assert_eq!((home13.kind, home13.priority), (TaskKind::Task, Priority::Low));
    assert_eq!(home13.due_date, Some(day("2027-01-17")));
    assert_eq!(maya.lane(home13), "To Do");
    assert_eq!(maya.place(home13), maya.lane_len(home13) - 1, "last in its lane");

    // Pins are each person's own: Maya's come from the sample file, Rami pinned WEB-14.
    let pins = |seen: &Seen| -> BTreeSet<String> {
        seen.s
            .pins
            .values()
            .map(|p| match seen.s.tasks.get(&p.item_id) {
                Some(t) => seen.reference(t),
                None => format!("module {}", seen.s.modules[&p.item_id].name),
            })
            .collect()
    };
    assert_eq!(pins(&maya), BTreeSet::from(["OB-1".to_string(), "module Board".to_string()]));
    // In the file's order: OB-1, then the module.
    let mut ob_pins: Vec<_> = maya.s.pins.values().filter(|p| p.project_id == maya.project("OB")).collect();
    ob_pins.sort_by(|a, b| a.position.cmp(&b.position));
    assert_eq!(ob_pins.iter().map(|p| p.kind).collect::<Vec<_>>(), [PinKind::Task, PinKind::Module]);

    // Each project's icon and theme come from the sample file: the Mac app's symbol names (the
    // outline ones it used before) and its theme colors, mode, intensity and grain.
    let look = |key: &str| {
        let p = &maya.s.projects[&maya.project(key)];
        (
            p.icon.as_str(),
            p.theme.colors.iter().map(String::as_str).collect::<Vec<_>>(),
            p.theme.mode,
            p.theme.intensity,
            p.theme.grain,
        )
    };
    assert_eq!(look("OB"), ("hammer", vec!["#6E5BF0", "#C45BD8"], ThemeMode::Auto, 60, 20));
    assert_eq!(look("WEB"), ("globe", vec!["#3D8BF2", "#5FD3C6"], ThemeMode::Auto, 50, 0));
    assert_eq!(look("HOME"), ("house", vec!["#F2A65A", "#F2D16B", "#E8736B"], ThemeMode::Light, 45, 30));
    assert_eq!(look("JP"), ("graduationcap", vec!["#E86FA8"], ThemeMode::Auto, 55, 0));
    assert_eq!(look("BLOG"), ("doc.text", vec![], ThemeMode::Dark, 30, 0));
    // The workspace's project order is the file's, the archived blog last.
    let mut order: Vec<_> = maya.s.projects.values().collect();
    order.sort_by(|a, b| a.position.cmp(&b.position));
    assert_eq!(order.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["OB", "WEB", "HOME", "JP", "BLOG"]);
    assert!(maya.s.projects[&maya.project("BLOG")].archived_at.is_some());

    // What each person sees and may do.
    let rami = Seen::sign_in(&server, "rami@contractor.test").await;
    assert_eq!(rami.keys(), ["WEB"]);
    assert_eq!(pins(&rami), BTreeSet::from(["WEB-14".to_string()]));
    let moved: Result<Value, SdkError> =
        rami.client.patch(&format!("/tasks/{}", rami.task("WEB-10").id), &json!({ "priority": "high" })).await;
    assert!(moved.is_ok(), "a guest editor edits: {moved:?}");

    let noura = Seen::sign_in(&server, "noura@client.test").await;
    assert_eq!(noura.keys(), ["HOME"]);
    let refused: Result<Value, SdkError> =
        noura.client.patch(&format!("/tasks/{}", noura.task("HOME-13").id), &json!({ "priority": "high" })).await;
    assert_eq!(refused.unwrap_err().status(), Some(403), "a guest viewer only reads");

    let jonas = Seen::sign_in(&server, "jonas@acme.test").await;
    assert_eq!(jonas.keys(), ["BLOG", "HOME", "JP", "OB"], "WEB is private");
    let lina = Seen::sign_in(&server, "lina@acme.test").await;
    assert_eq!(lina.keys(), ["BLOG", "JP", "OB", "WEB"], "HOME is private");
    let refused: Result<Value, SdkError> =
        lina.client.patch(&format!("/tasks/{}", lina.task("JP-3").id), &json!({ "priority": "high" })).await;
    assert_eq!(refused.unwrap_err().status(), Some(403), "a viewer row lowers an open project");
    let omar = Seen::sign_in(&server, "omar@acme.test").await;
    assert_eq!(omar.keys(), maya.keys(), "an admin sees every project");

    let tom = Client::new(&server.base).login("tom@acme.test", PASSWORD, "demo test").await;
    assert_eq!(tom.unwrap_err().status(), Some(403), "Tom is deactivated");

    // Search finds Arabic words, only in what the person can see.
    assert_eq!(maya.search("ترجمة").await, ["WEB-14"]);
    assert_eq!(rami.search("ترجمة").await, ["WEB-14"]);
    assert!(noura.search("ترجمة").await.is_empty());
    assert_eq!(noura.search("زليج").await, ["HOME-13"]);

    // Each person joined by an invite (Omar invited the guests), and one is still unused: Omar's,
    // for a guest.
    let invites: Value = maya.client.get(&format!("/workspaces/{}/invites", maya.ws)).await.unwrap();
    let by = |i: &Value| maya.person(i["created_by"].as_str().map(|id| id.parse().unwrap())).unwrap().to_string();
    let mut used: Vec<(String, String)> = invites
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["uses"] == 1)
        .map(|i| (i["role"].as_str().unwrap().to_string(), by(i)))
        .collect();
    used.sort();
    let expected = [
        ("admin", "Maya Chen"),
        ("guest", "Omar Haddad"),
        ("guest", "Omar Haddad"),
        ("member", "Maya Chen"),
        ("member", "Maya Chen"),
        ("member", "Maya Chen"),
    ];
    assert_eq!(used, expected.map(|(r, b)| (r.to_string(), b.to_string())));
    let pending: Vec<&Value> = invites.as_array().unwrap().iter().filter(|i| i["uses"] == 0).collect();
    assert_eq!(pending.len(), 1, "{invites}");
    assert_eq!((pending[0]["role"].as_str(), by(pending[0]).as_str()), (Some("guest"), "Omar Haddad"));

    // A second run leaves a set-up server alone.
    let again = demo::fill(&server.base, &server.setup_token, SAMPLE, today).await.unwrap();
    assert_eq!(again, Filled::AlreadySetUp);
    let after: Snapshot = maya.client.get(&format!("/workspaces/{}/snapshot", maya.ws)).await.unwrap();
    assert_eq!(after.tasks.len(), 59);
    assert_eq!(after.people.len(), 7);
}

#[tokio::test]
async fn due_dates_move_with_the_day_the_demo_is_made() {
    // On the prototype's own today, its dates come back as they were.
    let server = TestServer::start().await;
    demo::fill(&server.base, &server.setup_token, SAMPLE, day("2026-12-05")).await.unwrap();
    let maya = Seen::sign_in(&server, "maya@acme.test").await;
    let due = |r: &str| maya.task(r).due_date;
    assert_eq!(due("OB-7"), Some(day("2026-12-05")));
    assert_eq!(due("HOME-4"), Some(day("2026-12-09")));
    assert_eq!(due("WEB-3"), Some(day("2026-12-20")));
    assert_eq!(due("WEB-14"), Some(day("2026-12-09")));
    assert_eq!(due("WEB-15"), Some(day("2026-12-20")));
    assert_eq!(due("HOME-13"), Some(day("2026-12-12")));
}

#[tokio::test]
async fn the_demo_workspace_has_the_prototypes_chat() {
    let server = TestServer::start().await;
    demo::fill(&server.base, &server.setup_token, SAMPLE, day("2026-12-05")).await.unwrap();
    let maya = Seen::sign_in(&server, "maya@acme.test").await;

    // The prototype's channels: two public, a private one for Maya and Omar, a channel per
    // project (named after its key, its topic the project's name), and Maya's direct messages.
    assert_eq!(
        maya.channel_names(),
        ["blog", "dm Omar Haddad", "dm Rami Kassem", "general", "home", "jp", "leadership", "ob", "random", "web"]
    );
    let general = maya.channel("general");
    assert_eq!((general.kind, general.topic.as_str()), (ChannelKind::Public, "Company-wide news and questions"));
    assert_eq!(maya.channel("random").topic, "Off-topic");
    let leads = maya.channel("leadership");
    assert_eq!((leads.kind, leads.topic.as_str()), (ChannelKind::Private, "Hiring, budget, clients"));
    let mut inside: Vec<&str> = maya
        .s
        .channel_members
        .iter()
        .filter(|m| m.channel_id == leads.id)
        .map(|m| maya.s.people[&m.user_id].name.as_str())
        .collect();
    inside.sort();
    assert_eq!(inside, ["Maya Chen", "Omar Haddad"]);
    assert_eq!(maya.channel("ob").topic, maya.s.projects[&maya.project("OB")].name);

    // Messages, in the prototype's order, by the people it names.
    let said = |ms: &[MessageRecord]| -> Vec<(String, String)> {
        ms.iter().map(|m| (maya.s.people[&m.author_id].name.clone(), m.body.clone())).collect()
    };
    let mention = |name: &str| person_mention(maya.person_id(name), name);
    let general_said = said(&maya.messages("general").await);
    assert_eq!(general_said.len(), 7);
    assert_eq!(general_said[0].0, "Maya Chen");
    assert_eq!(general_said[2], ("Tom Price".into(), "Last day for me on Friday. Thanks all!".into()));
    assert_eq!(
        general_said[4],
        ("Lina Saleh".into(), format!("{} can you look at the release checklist before lunch?", mention("Maya Chen")))
    );
    assert!(general_said[6].1.starts_with("Status: the Arabic About page @WEB-14 is close."));
    let counts = [("random", 2), ("leadership", 2), ("ob", 3), ("web", 5), ("home", 3), ("jp", 1), ("blog", 0)];
    for (channel, n) in counts {
        assert_eq!(maya.messages(channel).await.len(), n, "{channel}");
    }
    let ob = maya.messages("ob").await;
    assert_eq!(ob[1].body, "Found a crash in `import` with an empty lane, filed as OB-7.");
    assert!(ob[1].edited_at.is_some(), "shown as edited");
    assert_eq!(
        ob[2].body,
        format!("{} {} release candidate on Tuesday?", mention("Jonas Weber"), mention("Lina Saleh"))
    );
    let web = said(&maya.messages("web").await);
    assert_eq!(web[1], ("Rami Kassem".into(), "تمام، سأبدأ بالترجمة اليوم. The Arabic version will be WEB-14.".into()));
    assert_eq!(said(&maya.messages("Omar Haddad").await).len(), 2);
    assert_eq!(
        said(&maya.messages("Rami Kassem").await),
        [("Maya Chen".to_string(), "Welcome aboard Rami.".to_string())]
    );

    // What Maya has read: the prototype's marks (general up to Jonas's standup note). Where it
    // leaves something unread before her own reply (web, Omar's direct message), her reply has
    // read it: posting reads what came before.
    assert_eq!(maya.unread("general"), (3, 1), "Lina's question mentions her");
    assert_eq!(maya.unread("random"), (2, 0));
    assert_eq!(maya.unread("leadership"), (0, 0));
    assert_eq!(maya.unread("ob"), (0, 0));
    assert_eq!(maya.unread("web"), (0, 0));
    assert_eq!(maya.unread("home"), (3, 0));
    assert_eq!(maya.unread("jp"), (1, 0));
    assert_eq!(maya.unread("Omar Haddad"), (0, 0));

    // The guests see their projects' channels and their own direct messages, nothing else.
    let rami = Seen::sign_in(&server, "rami@contractor.test").await;
    assert_eq!(rami.channel_names(), ["dm Lina Saleh", "dm Maya Chen", "web"]);
    assert_eq!(rami.unread("web"), (1, 0), "Maya's note after his last message");
    assert_eq!(rami.unread("Lina Saleh"), (0, 0));
    let noura = Seen::sign_in(&server, "noura@client.test").await;
    assert_eq!(noura.channel_names(), ["dm Jonas Weber", "home"]);
    assert_eq!(noura.unread("home"), (1, 1), "Jonas answered her by name");
    let lina = Seen::sign_in(&server, "lina@acme.test").await;
    assert_eq!(lina.unread("web"), (3, 1), "Rami asked her to review");
    assert_eq!(lina.unread("general"), (0, 0), "her status note came after Omar's reminder");
    let omar = Seen::sign_in(&server, "omar@acme.test").await;
    assert_eq!(omar.unread("general"), (1, 0));
}

/// The prototype's pages (`prototype/data.js`, `s.docs`), with `{d-rel}` and `{d-arch}` where its
/// text mentions those pages.
const PROTOTYPE_PAGES: &[(&str, Option<&str>, Option<&str>, &str)] = &[
    (
        "Team handbook",
        None,
        None,
        "# Team handbook\n\nHow Acme Studio works. Start with **Onboarding**.\n\n- Boards live per project.\n- Chat in the project channel, not in DMs, so guests can follow along.\n- Docs autosave. One person edits at a time.",
    ),
    (
        "Onboarding",
        None,
        Some("Team handbook"),
        "# Onboarding\n\n1. Accept your invite link.\n2. Set a password (at least 10 characters).\n3. Pin the projects you work on.\n\n> Guests see only the projects they were added to.",
    ),
    (
        "How we use OpenBoard",
        None,
        Some("Team handbook"),
        "## Lanes\n\nBacklog stays first. Done stays last.\n\n## Keys\n\nEvery task has an id like `OB-12`. Paste one in chat and people can find it with ⌘K.\n\n## Mentions\n\nType @ to mention a person, a work item like @OB-12, or a page like {d-rel}. People who can’t see the item get “Hidden work item” with no title.",
    ),
    (
        "دليل الكتابة بالعربية",
        None,
        None,
        "# دليل الكتابة بالعربية\n\nهذه الصفحة تختبر **اتجاه النص** في كل فقرة على حدة.\n\n- اكتب الأرقام هكذا: ١٢٣ أو 123، كلاهما صحيح.\n- المعرّفات مثل WEB-12 والروابط مثل https://example.com/ar تبقى بترتيبها اللاتيني.\n- التشكيل: مَرْحَبًا بِكُمْ — ولام ألف: لا، لأن.\n\nThis paragraph is English, so it reads left to right, even though the page title is Arabic.\n\n> اقتباس: الشريط يظهر على اليمين في الفقرة العربية.\n\n```\ncode blocks stay left to right\n```",
    ),
    (
        "Release checklist",
        Some("OB"),
        None,
        "# Release checklist\n\n- [ ] Bump version\n- [ ] Run `cargo test --locked`\n- [ ] Notarise the Mac build\n- [ ] Post in #ob\n\nBlocked by @OB-7. See {d-arch}.",
    ),
    (
        "Architecture notes",
        Some("OB"),
        None,
        "# Architecture notes\n\nThe server decides. The client keeps a copy of what you may see.\n\nEvents are an ordered log with a per-workspace sequence number.",
    ),
    (
        "Content plan",
        Some("WEB"),
        None,
        "# Content plan\n\n| Page | Owner |\n|---|---|\n| About | Rami |\n| Contact | Lina |\n\nShip the English site first, then Arabic.",
    ),
    (
        "صفحة من نحن — مسودة",
        Some("WEB"),
        Some("Content plan"),
        "# من نحن\n\nنحن استوديو صغير يصمّم مواقع وتطبيقات منذ عام ٢٠٢٠.\n\nعملنا مع أكثر من 40 عميلاً، منهم مشروع WEB-12 الذي فاز بجائزة.\n\nللتواصل: https://example.com/ar/contact",
    ),
    (
        "Kitchen budget",
        Some("HOME"),
        None,
        "# Kitchen budget\n\n- Counters: 3 quotes pending (HOME-4)\n- Tiles: زليج from the Fez supplier\n- Total cap: 18,000",
    ),
];

#[tokio::test]
async fn the_demo_workspace_has_the_prototypes_pages() {
    let server = TestServer::start().await;
    demo::fill(&server.base, &server.setup_token, SAMPLE, day("2026-12-05")).await.unwrap();
    let maya = Seen::sign_in(&server, "maya@acme.test").await;
    assert_eq!(maya.s.docs.len(), 9);

    // The prototype's tree: the handbook with two pages under it and the Arabic page in the
    // workspace; two pages in OB, the content plan with the Arabic About draft under it in WEB, the
    // kitchen budget in HOME.
    let tree = |project: Option<&str>| -> Vec<(usize, String)> { maya.page_tree(project) };
    let t = |depth: usize, title: &str| (depth, title.to_string());
    assert_eq!(
        tree(None),
        [t(0, "Team handbook"), t(1, "Onboarding"), t(1, "How we use OpenBoard"), t(0, "دليل الكتابة بالعربية")]
    );
    assert_eq!(tree(Some("OB")), [t(0, "Release checklist"), t(0, "Architecture notes")]);
    assert_eq!(tree(Some("WEB")), [t(0, "Content plan"), t(1, "صفحة من نحن — مسودة")]);
    assert_eq!(tree(Some("HOME")), [t(0, "Kitchen budget")]);

    // Their text is the prototype's, its page mentions naming the real pages.
    let mention = |title: &str| doc_mention(maya.page(title).id, title);
    for (title, project, parent, text) in PROTOTYPE_PAGES {
        let page = maya.page(title);
        let expected =
            text.replace("{d-rel}", &mention("Release checklist")).replace("{d-arch}", &mention("Architecture notes"));
        assert_eq!(page.content, expected, "{title}");
        assert_eq!(page.project_id, project.map(|k| maya.project(k)), "{title}");
        assert_eq!(page.parent_id, parent.map(|p| maya.page(p).id), "{title}");
        assert!(page.archived_at.is_none());
    }

    // History: made by Maya, then edited by Lina (Rami on WEB; Jonas on HOME, which Lina can't
    // see). Restoring the first revision would give back the text before its last paragraph.
    for (title, project, _, _) in PROTOTYPE_PAGES {
        let page = maya.page(title);
        let revisions: Vec<RevisionRecord> = maya.client.get(&format!("/docs/{}/revisions", page.id)).await.unwrap();
        let who: Vec<(String, Option<&str>)> =
            revisions.iter().map(|r| (format!("{:?}", r.note).to_lowercase(), maya.person(r.actor_id))).collect();
        let editor = match project {
            Some("WEB") => "Rami Kassem",
            Some("HOME") => "Jonas Weber",
            _ => "Lina Saleh",
        };
        assert_eq!(who, [("edited".to_string(), Some(editor)), ("created".to_string(), Some("Maya Chen"))], "{title}");
        assert_eq!(page.version, 2, "{title}");
        assert_eq!(page.created_by, Some(maya.person_id("Maya Chen")));
        assert_eq!(page.updated_by, Some(maya.person_id(editor)));
        let first = &revisions[1].content;
        assert!(page.content.starts_with(first.as_str()) && first.len() < page.content.len(), "{title}");
    }

    // The messages that mention pages name the real ones.
    let general = maya.messages("general").await;
    assert!(general[6].body.ends_with(&format!("Launch steps are in {}.", mention("Release checklist"))));
    let web = maya.messages("web").await;
    let moved = web.iter().find(|m| m.body.starts_with("Moved @WEB-14 to review.")).expect("Rami's note");
    assert_eq!(moved.body, format!("Moved @WEB-14 to review. Draft: {}", mention("صفحة من نحن — مسودة")));

    // Who sees which: members see the workspace's pages and their projects'; guests only their
    // projects' pages.
    let titles = |seen: &Seen| -> BTreeSet<String> { seen.s.docs.values().map(|d| d.title.clone()).collect() };
    let lina = Seen::sign_in(&server, "lina@acme.test").await;
    assert!(!titles(&lina).contains("Kitchen budget"), "Lina isn't on HOME");
    assert_eq!(titles(&lina).len(), 8);
    let rami = Seen::sign_in(&server, "rami@contractor.test").await;
    assert_eq!(titles(&rami), BTreeSet::from(["Content plan".to_string(), "صفحة من نحن — مسودة".to_string()]));
    let noura = Seen::sign_in(&server, "noura@client.test").await;
    assert_eq!(titles(&noura), BTreeSet::from(["Kitchen budget".to_string()]));

    // Search finds pages by their words, Arabic ones too.
    for (q, title) in
        [("budget", "Kitchen budget"), ("الكتابة", "دليل الكتابة بالعربية"), ("استوديو", "صفحة من نحن — مسودة")]
    {
        let found: Value =
            maya.client.get(&format!("/workspaces/{}/search?q={}", maya.ws, urlencode(q))).await.unwrap();
        let pages: Vec<&str> = found["docs"].as_array().unwrap().iter().map(|d| d["title"].as_str().unwrap()).collect();
        assert_eq!(pages, [title], "{q}");
    }
}
