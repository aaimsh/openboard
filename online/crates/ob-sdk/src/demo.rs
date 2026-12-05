//! The demo workspace of the requirements prototype, so the app can be tried with the same data:
//! Acme Studio with the sample projects (`samples/sample-data.json`), seven people in every role,
//! two private projects, two guests, assignees, Arabic tasks, pins, a pending invite, chat
//! (channels, direct messages, messages and read marks) and pages.
//!
//! Everything is made through the API by the person who would do it, so the server's rules apply
//! on the way. `scripts/try.sh` runs it through `examples/demo.rs`; `ob-server/tests/demo.rs`
//! checks the result against the prototype.
use std::collections::HashMap;

use chrono::NaiveDate;
use ob_shared::records::{ChannelRecord, DocRecord, MessageRecord, Snapshot, TaskRecord};
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::rest::{Client, SdkError};

pub const WORKSPACE: &str = "Acme Studio";

/// Everyone's password.
pub const PASSWORD: &str = "openboard-demo";

/// The prototype's today. Due dates keep their distance from it: what the prototype showed due
/// today is due on the day the demo is made.
pub fn prototype_today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 5).expect("a real date")
}

/// The sample file was exported 18 days before the prototype's today, which moved its due dates
/// by that much.
pub const SAMPLE_DAYS: i64 = 18;

/// Today on this computer's clock, for the demo's due dates.
pub fn local_today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub struct Person {
    /// The short name the tables below use.
    pub key: &'static str,
    pub name: &'static str,
    pub email: &'static str,
    /// `owner`, `admin`, `member` or `guest`.
    pub role: &'static str,
    pub color: &'static str,
    /// Project roles: (project key, `manager` | `editor` | `viewer`).
    pub projects: &'static [(&'static str, &'static str)],
    /// Who sent their invite (the prototype's audit log).
    pub invited_by: &'static str,
    /// Deactivated once the rest is made: can't sign in, keeps their history.
    pub deactivated: bool,
}

/// The owner first: setting up the server makes her.
pub const PEOPLE: &[Person] = &[
    Person {
        key: "maya",
        name: "Maya Chen",
        email: "maya@acme.test",
        role: "owner",
        color: "#7048e8",
        projects: &[],
        invited_by: "",
        deactivated: false,
    },
    Person {
        key: "omar",
        name: "Omar Haddad",
        email: "omar@acme.test",
        role: "admin",
        color: "#1c7ed6",
        projects: &[],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "lina",
        name: "Lina Saleh",
        email: "lina@acme.test",
        role: "member",
        color: "#0ca678",
        projects: &[("OB", "editor"), ("WEB", "manager"), ("JP", "viewer")],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "jonas",
        name: "Jonas Weber",
        email: "jonas@acme.test",
        role: "member",
        color: "#e8590c",
        projects: &[("OB", "manager"), ("HOME", "manager")],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "rami",
        name: "Rami Kassem",
        email: "rami@contractor.test",
        role: "guest",
        color: "#c2255c",
        projects: &[("WEB", "editor")],
        invited_by: "omar",
        deactivated: false,
    },
    Person {
        key: "noura",
        name: "نورة العتيبي",
        email: "noura@client.test",
        role: "guest",
        color: "#5c940d",
        projects: &[("HOME", "viewer")],
        invited_by: "omar",
        deactivated: false,
    },
    Person {
        key: "tom",
        name: "Tom Price",
        email: "tom@acme.test",
        role: "member",
        color: "#868e96",
        projects: &[("OB", "editor")],
        invited_by: "maya",
        deactivated: true,
    },
];

/// Projects only their members see; the others are open to every member.
pub const PRIVATE_PROJECTS: &[&str] = &["WEB", "HOME"];

/// Who each sample task is assigned to: the prototype's rotation over each project's people.
pub const ASSIGNEES: &[(&str, &str)] = &[
    ("HOME-4", "jonas"),
    ("HOME-7", "maya"),
    ("HOME-10", "jonas"),
    ("HOME-2", "maya"),
    ("HOME-8", "jonas"),
    ("HOME-11", "maya"),
    ("HOME-6", "jonas"),
    ("HOME-12", "maya"),
    ("JP-1", "omar"),
    ("JP-5", "omar"),
    ("JP-2", "omar"),
    ("JP-7", "omar"),
    ("OB-1", "jonas"),
    ("OB-7", "lina"),
    ("OB-12", "omar"),
    ("OB-16", "maya"),
    ("OB-2", "jonas"),
    ("OB-8", "lina"),
    ("OB-13", "omar"),
    ("OB-17", "maya"),
    ("OB-3", "jonas"),
    ("OB-9", "lina"),
    ("OB-18", "omar"),
    ("OB-10", "maya"),
    ("OB-19", "jonas"),
    ("OB-5", "lina"),
    ("OB-11", "omar"),
    ("OB-6", "maya"),
    ("OB-21", "jonas"),
    ("OB-22", "lina"),
    ("WEB-5", "lina"),
    ("WEB-9", "rami"),
    ("WEB-11", "maya"),
    ("WEB-6", "lina"),
    ("WEB-10", "rami"),
    ("WEB-12", "maya"),
    ("WEB-7", "lina"),
    ("WEB-13", "rami"),
    ("WEB-4", "maya"),
];

/// Tom's open tasks. Deactivating him unassigns them, as the prototype's audit log says
/// ("3 open tasks unassigned").
pub const TOM_TASKS: &[&str] = &["OB-4", "OB-14", "OB-15"];

pub struct NewTask {
    /// The id the task must get, such as `WEB-14`.
    pub reference: &'static str,
    /// Who makes it.
    pub by: &'static str,
    pub lane: &'static str,
    pub title: &'static str,
    pub notes: &'static str,
    pub kind: &'static str,
    pub priority: &'static str,
    /// As the prototype showed it; moved like the sample's.
    pub due: &'static str,
    pub assignee: &'static str,
    pub labels: &'static [&'static str],
    pub on_top: bool,
}

/// The prototype's Arabic and mixed-direction tasks.
pub const NEW_TASKS: &[NewTask] = &[
    NewTask {
        reference: "WEB-14",
        by: "lina",
        lane: "In Progress",
        title: "ترجمة صفحة «من نحن» إلى العربية",
        notes: "نحتاج نسخة عربية من صفحة **من نحن** قبل الإطلاق.\n\n- راجع النص الإنجليزي في WEB-9 أولاً.\n- استخدم الأرقام العربية: ١٢ مشروعاً منذ ٢٠٢٠.\n- الرابط النهائي: https://example.com/ar/about\n\nThe English source is final; only the Arabic copy is open.",
        kind: "task",
        priority: "high",
        due: "2026-12-09",
        assignee: "rami",
        labels: &["Content"],
        on_top: true,
    },
    NewTask {
        reference: "WEB-15",
        by: "rami",
        lane: "To Do",
        title: "إصلاح رابط WEB-12 في https://example.com/ar قبل ٢٠ ديسمبر",
        notes: "",
        kind: "bug",
        priority: "medium",
        due: "2026-12-20",
        assignee: "lina",
        labels: &["Bug"],
        on_top: true,
    },
    NewTask {
        reference: "HOME-13",
        by: "jonas",
        lane: "To Do",
        title: "Order the زليج tiles for the bathroom wall",
        notes: "",
        kind: "task",
        priority: "low",
        due: "2026-12-12",
        assignee: "jonas",
        labels: &[],
        on_top: false,
    },
];

/// Pins besides the owner's, which come with the sample file (OB-1 and the module Board).
pub const PINS: &[(&str, &str)] = &[("rami", "WEB-14")];

/// A channel besides each project's own, which the server makes with the project.
pub struct DemoChannel {
    pub name: &'static str,
    /// `public` or `private`.
    pub kind: &'static str,
    pub topic: &'static str,
    pub by: &'static str,
    /// The others in a private channel.
    pub members: &'static [&'static str],
}

pub const CHANNELS: &[DemoChannel] = &[
    DemoChannel { name: "general", kind: "public", topic: "Company-wide news and questions", by: "maya", members: &[] },
    DemoChannel { name: "random", kind: "public", topic: "Off-topic", by: "maya", members: &[] },
    DemoChannel {
        name: "leadership",
        kind: "private",
        topic: "Hiring, budget, clients",
        by: "maya",
        members: &["omar"],
    },
];

/// Direct messages: who starts it (the one who wrote first), and with whom.
pub const DMS: &[(&str, &str)] =
    &[("omar", "maya"), ("rami", "lina"), ("maya", "rami"), ("noura", "jonas"), ("jonas", "lina")];

/// A page of the prototype. `key` is its id there (`d-hand`), which names it in these tables: a
/// page's `parent`, and `@[Title](doc:key)` mentions in pages and messages.
pub struct DemoPage {
    pub key: &'static str,
    /// The project's key; none for a workspace page.
    pub project: Option<&'static str>,
    pub parent: Option<&'static str>,
    pub title: &'static str,
    pub content: &'static str,
    /// Who edited it after Maya made it, as its History shows (the prototype names Lina, or Rami
    /// on WEB; Jonas on HOME, which Lina can't see).
    pub edited_by: &'static str,
}

/// The prototype's pages, in its order. Maya makes each with its text up to the last paragraph;
/// the person who edited it adds that paragraph.
pub const PAGES: &[DemoPage] = &[
    DemoPage {
        key: "d-hand",
        project: None,
        parent: None,
        title: "Team handbook",
        content: "# Team handbook\n\nHow Acme Studio works. Start with **Onboarding**.\n\n- Boards live per project.\n- Chat in the project channel, not in DMs, so guests can follow along.\n- Docs autosave. One person edits at a time.",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-onb",
        project: None,
        parent: Some("d-hand"),
        title: "Onboarding",
        content: "# Onboarding\n\n1. Accept your invite link.\n2. Set a password (at least 10 characters).\n3. Pin the projects you work on.\n\n> Guests see only the projects they were added to.",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-how",
        project: None,
        parent: Some("d-hand"),
        title: "How we use OpenBoard",
        content: "## Lanes\n\nBacklog stays first. Done stays last.\n\n## Keys\n\nEvery task has an id like `OB-12`. Paste one in chat and people can find it with ⌘K.\n\n## Mentions\n\nType @ to mention a person, a work item like @OB-12, or a page like @[Release checklist](doc:d-rel). People who can’t see the item get “Hidden work item” with no title.",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-ar",
        project: None,
        parent: None,
        title: "دليل الكتابة بالعربية",
        content: "# دليل الكتابة بالعربية\n\nهذه الصفحة تختبر **اتجاه النص** في كل فقرة على حدة.\n\n- اكتب الأرقام هكذا: ١٢٣ أو 123، كلاهما صحيح.\n- المعرّفات مثل WEB-12 والروابط مثل https://example.com/ar تبقى بترتيبها اللاتيني.\n- التشكيل: مَرْحَبًا بِكُمْ — ولام ألف: لا، لأن.\n\nThis paragraph is English, so it reads left to right, even though the page title is Arabic.\n\n> اقتباس: الشريط يظهر على اليمين في الفقرة العربية.\n\n```\ncode blocks stay left to right\n```",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-rel",
        project: Some("OB"),
        parent: None,
        title: "Release checklist",
        content: "# Release checklist\n\n- [ ] Bump version\n- [ ] Run `cargo test --locked`\n- [ ] Notarise the Mac build\n- [ ] Post in #ob\n\nBlocked by @OB-7. See @[Architecture notes](doc:d-arch).",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-arch",
        project: Some("OB"),
        parent: None,
        title: "Architecture notes",
        content: "# Architecture notes\n\nThe server decides. The client keeps a copy of what you may see.\n\nEvents are an ordered log with a per-workspace sequence number.",
        edited_by: "lina",
    },
    DemoPage {
        key: "d-content",
        project: Some("WEB"),
        parent: None,
        title: "Content plan",
        content: "# Content plan\n\n| Page | Owner |\n|---|---|\n| About | Rami |\n| Contact | Lina |\n\nShip the English site first, then Arabic.",
        edited_by: "rami",
    },
    DemoPage {
        key: "d-about-ar",
        project: Some("WEB"),
        parent: Some("d-content"),
        title: "صفحة من نحن — مسودة",
        content: "# من نحن\n\nنحن استوديو صغير يصمّم مواقع وتطبيقات منذ عام ٢٠٢٠.\n\nعملنا مع أكثر من 40 عميلاً، منهم مشروع WEB-12 الذي فاز بجائزة.\n\nللتواصل: https://example.com/ar/contact",
        edited_by: "rami",
    },
    DemoPage {
        key: "d-budget",
        project: Some("HOME"),
        parent: None,
        title: "Kitchen budget",
        content: "# Kitchen budget\n\n- Counters: 3 quotes pending (HOME-4)\n- Tiles: زليج from the Fez supplier\n- Total cap: 18,000",
        edited_by: "jonas",
    },
];

/// The text a page was made with: everything before its last paragraph.
pub fn first_draft(content: &str) -> &str {
    content.rsplit_once("\n\n").map_or(content, |(before, _)| before)
}

/// A message of the prototype. `channel` is a channel's name (a project's is its key in lower
/// case) or `a/b` for the direct message between `a` and `b`. In `body`, `@name` mentions a
/// person by the tables' short name and `@[Title](doc:...)` a page.
pub struct DemoMessage {
    pub channel: &'static str,
    pub by: &'static str,
    /// How long before the prototype's now it was written: the order they are posted in.
    pub minutes_ago: i64,
    pub body: &'static str,
    /// For a message the prototype shows as edited: what it said first.
    pub first: &'static str,
}

const fn m(channel: &'static str, by: &'static str, minutes_ago: i64, body: &'static str) -> DemoMessage {
    DemoMessage { channel, by, minutes_ago, body, first: "" }
}

/// The prototype's messages, in its order (the read marks below count in it).
pub const MESSAGES: &[DemoMessage] = &[
    m(
        "general",
        "maya",
        900,
        "Welcome to **OpenBoard Online**, everyone. Boards, chat and docs now live in one place.",
    ),
    m(
        "general",
        "omar",
        880,
        "Invites for Rami and Noura went out. Both are **guests**, so they only see their own projects.",
    ),
    m("general", "tom", 870, "Last day for me on Friday. Thanks all!"),
    m("general", "jonas", 300, "Standup notes are in the doc *Team handbook › Onboarding*."),
    m("general", "lina", 40, "@maya can you look at the release checklist before lunch?"),
    m("general", "omar", 12, "Reminder: office closed on the 18th."),
    m(
        "general",
        "lina",
        8,
        "Status: the Arabic About page @WEB-14 is close. Launch steps are in @[Release checklist](doc:d-rel).",
    ),
    m("random", "jonas", 600, "Anyone up for coffee at 3?"),
    m("random", "lina", 590, "Yes ☕"),
    m(
        "leadership",
        "omar",
        700,
        "Budget for Q1 is in the HOME doc, but that is a client project. Keep the numbers here.",
    ),
    m("leadership", "maya", 20, "Agreed. @omar let us review on Monday."),
    m("ob", "jonas", 400, "Moved OB-12 to In Progress. Drop animation looks good on the M3 Mac."),
    DemoMessage {
        channel: "ob",
        by: "lina",
        minutes_ago: 120,
        body: "Found a crash in `import` with an empty lane, filed as OB-7.",
        first: "Found a crash in `import` with an empty lane.",
    },
    m("ob", "maya", 15, "@jonas @lina release candidate on Tuesday?"),
    m("web", "lina", 500, "@rami the About page copy is final in English, see WEB-9."),
    m("web", "rami", 480, "تمام، سأبدأ بالترجمة اليوم. The Arabic version will be WEB-14."),
    m("web", "rami", 30, "المسودة جاهزة في صفحة «صفحة من نحن — مسودة». الرجاء المراجعة يا @lina"),
    m("web", "rami", 10, "Moved @WEB-14 to review. Draft: @[صفحة من نحن — مسودة](doc:d-about-ar)"),
    m(
        "web",
        "maya",
        6,
        "Looks great. One fix: keep **WEB-12** and the URL https://example.com/ar in Latin order inside the Arabic sentence.",
    ),
    m("home", "jonas", 800, "Plumber booked for Wednesday 9:00."),
    m("home", "noura", 300, "شكراً يا يوناس. هل يمكن إضافة صورة البلاط الجديد؟"),
    m("home", "jonas", 50, "@noura added to HOME-13. Delivery in about ١٠ أيام."),
    m("jp", "omar", 1000, "頑張って! N4 mock test is on the board."),
    m("maya/omar", "omar", 200, "Do we keep Tom's tasks assigned after he leaves?"),
    m("maya/omar", "maya", 190, "No, deactivating him unassigns his open tasks. His history stays."),
    m("lina/rami", "rami", 100, "Hi Lina, quick question about the hero image sizes."),
    m("lina/rami", "lina", 95, "Use 1600px wide, WebP. Details in WEB-7."),
    m("maya/rami", "maya", 2000, "Welcome aboard Rami."),
    m("jonas/noura", "noura", 60, "مرحباً، متى يصل الدش الجديد؟"),
    m("jonas/noura", "jonas", 55, "Thursday. سأرسل لك التفاصيل."),
    m("jonas/lina", "jonas", 5, "Lunch?"),
];

/// The prototype's read marks: who has read up to which message (an index into [`MESSAGES`]).
/// Everything else after someone's own last message is unread for them; posting reads what came
/// before, so a mark before one's own reply changes nothing.
pub const READS: &[(&str, usize)] = &[
    ("maya", 3),
    ("maya", 12),
    ("maya", 16),
    ("maya", 10),
    ("omar", 5),
    ("lina", 4),
    ("lina", 15),
    ("rami", 16),
    ("rami", 26),
    ("noura", 20),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filled {
    /// The server was new; the demo workspace is made.
    Made,
    /// The server was already set up; nothing changed.
    AlreadySetUp,
}

/// Makes the demo workspace on a server that isn't set up yet. `sample` is the text of
/// `samples/sample-data.json`; `today` decides the due dates.
pub async fn fill(server: &str, setup_token: &str, sample: &str, today: NaiveDate) -> Result<Filled, String> {
    let anon = Client::new(server);
    if anon.meta().await.map_err(failed("reaching the server"))?.set_up {
        return Ok(Filled::AlreadySetUp);
    }
    let owner = &PEOPLE[0];
    let signed = anon
        .setup(setup_token, WORKSPACE, owner.name, owner.email, PASSWORD)
        .await
        .map_err(failed("setting up the workspace"))?;
    let ws = signed.workspaces.first().ok_or("setting up gave no workspace")?.id;
    let maya = anon.with_token(&signed.token);
    let mut people: HashMap<&str, (Client, Uuid)> = HashMap::from([(owner.key, (maya.clone(), signed.user.id))]);

    // The sample projects, with their due dates moved to today.
    let shift = SAMPLE_DAYS + (today - prototype_today()).num_days();
    let file = move_due_dates(sample, shift)?;
    maya.send_raw(
        Method::POST,
        &format!("/workspaces/{ws}/import?mode=merge&visibility=open"),
        Some(file.into_bytes()),
    )
    .await
    .map_err(failed("importing the sample projects"))?;
    let snapshot: Snapshot =
        maya.get(&format!("/workspaces/{ws}/snapshot")).await.map_err(failed("reading the workspace"))?;
    let index = Index(&snapshot);
    for key in PRIVATE_PROJECTS {
        let body = json!({ "visibility": "private" });
        let _: Value = maya
            .patch(&format!("/projects/{}", index.project(key)?), &body)
            .await
            .map_err(failed(&format!("making {key} private")))?;
    }

    // Everyone else joins by invite, with their project roles.
    for person in &PEOPLE[1..] {
        let inviter = &people.get(person.invited_by).ok_or("an inviter joins before the people they invite")?.0;
        let projects = person
            .projects
            .iter()
            .map(|(key, role)| Ok(json!({ "project_id": index.project(key)?, "role": role })))
            .collect::<Result<Vec<Value>, String>>()?;
        let invite: Value = inviter
            .post(&format!("/workspaces/{ws}/invites"), &json!({ "role": person.role, "projects": projects }))
            .await
            .map_err(failed(&format!("inviting {}", person.name)))?;
        let token = invite["token"].as_str().ok_or("an invite came without its token")?;
        let joined = anon
            .accept_invite(token, person.name, person.email, PASSWORD)
            .await
            .map_err(failed(&format!("{} joining", person.name)))?;
        people.insert(person.key, (anon.with_token(&joined.token), joined.user.id));
    }
    for person in PEOPLE {
        let _: Value = people[person.key]
            .0
            .patch("/me", &json!({ "color": person.color }))
            .await
            .map_err(failed(&format!("setting {}'s color", person.name)))?;
    }

    // Assignees: Lina manages WEB and hands out its work; Maya the rest.
    for (reference, who) in ASSIGNEES.iter().copied().chain(TOM_TASKS.iter().map(|r| (*r, "tom"))) {
        let by = if reference.starts_with("WEB-") { "lina" } else { "maya" };
        let body = json!({ "assignee_id": people[who].1 });
        let _: TaskRecord = people[by]
            .0
            .patch(&format!("/tasks/{}", index.task(reference)?), &body)
            .await
            .map_err(failed(&format!("assigning {reference}")))?;
    }

    let mut made: HashMap<&str, Uuid> = HashMap::new();
    for task in NEW_TASKS {
        let (key, _) = split(task.reference)?;
        let project = index.project(key)?;
        let labels = task.labels.iter().map(|name| index.label(project, name)).collect::<Result<Vec<_>, _>>()?;
        let due = move_date(task.due, (today - prototype_today()).num_days())?;
        let body = json!({
            "lane_id": index.lane(project, task.lane)?, "title": task.title, "notes": task.notes,
            "kind": task.kind, "priority": task.priority, "due_date": due, "label_ids": labels,
            "assignee_id": people[task.assignee].1, "on_top": task.on_top,
        });
        let record: TaskRecord = people[task.by]
            .0
            .post(&format!("/projects/{project}/tasks"), &body)
            .await
            .map_err(failed(&format!("making {}", task.reference)))?;
        let got = format!("{key}-{}", record.number);
        if got != task.reference {
            return Err(format!("the server numbered {} as {got}", task.reference));
        }
        made.insert(task.reference, record.id);
    }
    for (who, reference) in PINS {
        let task = match made.get(reference) {
            Some(id) => *id,
            None => index.task(reference)?,
        };
        let _: Value = people[who]
            .0
            .post(&format!("/workspaces/{ws}/pins"), &json!({ "kind": "task", "item_id": task }))
            .await
            .map_err(failed(&format!("pinning {reference}")))?;
    }

    let pages = pages(ws, &people, &index).await?;
    chat(ws, &people, &pages, &snapshot).await?;

    // An invite nobody has used yet: Omar's, for a guest who may read HOME.
    let body = json!({ "role": "guest", "projects": [{ "project_id": index.project("HOME")?, "role": "viewer" }] });
    let _: Value = people["omar"]
        .0
        .post(&format!("/workspaces/{ws}/invites"), &body)
        .await
        .map_err(failed("making the pending invite"))?;

    for person in PEOPLE.iter().filter(|p| p.deactivated) {
        maya.send_raw(Method::POST, &format!("/workspaces/{ws}/members/{}/deactivate", people[person.key].1), None)
            .await
            .map_err(failed(&format!("deactivating {}", person.name)))?;
    }
    Ok(Filled::Made)
}

/// The pages: Maya makes each, in the prototype's order and each after the one made before it in
/// the same place, from its first draft; once all exist (pages mention pages made after them),
/// the person who edited it saves its whole text. Returns the pages' ids by key.
async fn pages(
    ws: Uuid,
    people: &HashMap<&str, (Client, Uuid)>,
    index: &Index<'_>,
) -> Result<HashMap<&'static str, Uuid>, String> {
    let maya = &people["maya"].0;
    let mut made: HashMap<&'static str, Uuid> = HashMap::new();
    let mut last: HashMap<(Option<&str>, Option<&str>), Uuid> = HashMap::new();
    for page in PAGES {
        let project = page.project.map(|key| index.project(key)).transpose()?;
        let parent = page.parent.map(|key| made.get(key).copied().ok_or(format!("no page {key}"))).transpose()?;
        let after = last.get(&(page.project, page.parent)).copied();
        let body = json!({
            "project_id": project, "parent_id": parent, "after": after, "title": page.title,
            "content": first_draft(page.content),
        });
        let record: DocRecord = maya
            .post(&format!("/workspaces/{ws}/docs"), &body)
            .await
            .map_err(failed(&format!("making the page {}", page.title)))?;
        made.insert(page.key, record.id);
        last.insert((page.project, page.parent), record.id);
    }
    for page in PAGES {
        let body = json!({ "base_version": 1, "content": written(page.content, people, &made)? });
        let _: DocRecord = people[page.edited_by]
            .0
            .put(&format!("/docs/{}/content", made[page.key]), &body)
            .await
            .map_err(failed(&format!("{} editing the page {}", page.edited_by, page.title)))?;
    }
    Ok(made)
}

/// The channels, direct messages, messages and read marks, made by the people who would.
async fn chat(
    ws: Uuid,
    people: &HashMap<&str, (Client, Uuid)>,
    pages: &HashMap<&str, Uuid>,
    snapshot: &Snapshot,
) -> Result<(), String> {
    let mut channels: HashMap<String, Uuid> = HashMap::new();
    // Each project's channel comes with it, named after its key.
    for c in snapshot.channels.values() {
        channels.insert(c.name.clone(), c.id);
    }
    for c in CHANNELS {
        let members = c.members.iter().map(|who| people[who].1).collect::<Vec<_>>();
        let body = json!({ "kind": c.kind, "name": c.name, "topic": c.topic, "members": members });
        let made: ChannelRecord = people[c.by]
            .0
            .post(&format!("/workspaces/{ws}/channels"), &body)
            .await
            .map_err(failed(&format!("making #{}", c.name)))?;
        channels.insert(c.name.to_string(), made.id);
    }
    for (from, to) in DMS {
        let made: ChannelRecord = people[from]
            .0
            .post(&format!("/workspaces/{ws}/dms"), &json!({ "user_id": people[to].1 }))
            .await
            .map_err(failed(&format!("{from} writing to {to}")))?;
        channels.insert(dm_name(from, to), made.id);
    }

    // Oldest first, so each channel's order is the prototype's.
    let mut order: Vec<usize> = (0..MESSAGES.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(MESSAGES[i].minutes_ago));
    let mut posted: HashMap<usize, (Uuid, i64)> = HashMap::new();
    for i in order {
        let message = &MESSAGES[i];
        let channel = channel_id(&channels, message.channel)?;
        let client = &people.get(message.by).ok_or_else(|| format!("no {}", message.by))?.0;
        let first = if message.first.is_empty() { message.body } else { message.first };
        let record: MessageRecord = client
            .post(&format!("/channels/{channel}/messages"), &json!({ "body": written(first, people, pages)? }))
            .await
            .map_err(failed(&format!("posting message {i}")))?;
        if !message.first.is_empty() {
            let body = json!({ "body": written(message.body, people, pages)? });
            let _: MessageRecord = client
                .patch(&format!("/messages/{}", record.id), &body)
                .await
                .map_err(failed(&format!("editing message {i}")))?;
        }
        posted.insert(i, (channel, record.seq));
    }
    for (who, i) in READS {
        let (channel, seq) = posted.get(i).ok_or_else(|| format!("no message {i}"))?;
        let _: Value = people[who]
            .0
            .post(&format!("/channels/{channel}/read"), &json!({ "seq": seq }))
            .await
            .map_err(failed(&format!("{who} reading message {i}")))?;
    }
    Ok(())
}

/// The name the tables give the direct message between `a` and `b`.
fn dm_name(a: &str, b: &str) -> String {
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    format!("{low}/{high}")
}

fn channel_id(channels: &HashMap<String, Uuid>, name: &str) -> Result<Uuid, String> {
    let key = match name.split_once('/') {
        Some((a, b)) => dm_name(a, b),
        None => name.to_string(),
    };
    channels.get(&key).copied().ok_or_else(|| format!("no channel {name}"))
}

/// A message or page as stored: `@name` as a mention of that person, `@[Title](doc:key)` as a
/// mention of the page made for that key.
fn written(body: &str, people: &HashMap<&str, (Client, Uuid)>, pages: &HashMap<&str, Uuid>) -> Result<String, String> {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if let Some(page) = after.strip_prefix('[')
            && let Some((title, tail)) = page.split_once("](doc:")
            && let Some((key, tail)) = tail.split_once(')')
        {
            let id = pages.get(key).ok_or_else(|| format!("no page {key} for a mention"))?;
            out.push_str(&ob_shared::chat::doc_mention(*id, title));
            rest = tail;
            continue;
        }
        let word_end = after.find(|c: char| !c.is_alphanumeric()).unwrap_or(after.len());
        let word = &after[..word_end];
        let starts_word = !out.chars().last().is_some_and(char::is_alphanumeric);
        match PEOPLE.iter().find(|p| p.key == word).filter(|_| starts_word) {
            Some(p) => {
                out.push_str(&ob_shared::chat::person_mention(people[p.key].1, p.name));
                rest = &after[word_end..];
            }
            None => {
                out.push('@');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// Who can sign in, for the terminal.
pub fn people_table() -> String {
    let mut out = format!("Everyone's password is {PASSWORD}\n\n");
    for p in PEOPLE {
        let mut what = p.role.to_string();
        if !p.projects.is_empty() {
            let roles: Vec<String> = p.projects.iter().map(|(key, role)| format!("{key} {role}")).collect();
            what = format!("{what}: {}", roles.join(", "));
        }
        if p.deactivated {
            what = format!("{}, deactivated (can't sign in)", p.role);
        }
        out.push_str(&format!("  {:<22} {:<14} {what}\n", p.email, p.name));
    }
    out
}

fn failed(what: &str) -> impl Fn(SdkError) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// `WEB-14` as (`WEB`, 14).
fn split(reference: &str) -> Result<(&str, i64), String> {
    reference
        .split_once('-')
        .and_then(|(key, n)| Some((key, n.parse().ok()?)))
        .ok_or_else(|| format!("{reference} is not a task id"))
}

fn move_date(date: &str, days: i64) -> Result<String, String> {
    let date: NaiveDate = date.parse().map_err(|_| format!("{date} is not a date"))?;
    let moved = date
        .checked_add_signed(chrono::Duration::days(days))
        .ok_or_else(|| format!("{date} moved by {days} days is no date"))?;
    Ok(moved.format("%Y-%m-%d").to_string())
}

/// The export file with every task's due date moved by `days`.
fn move_due_dates(file: &str, days: i64) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(file).map_err(|e| format!("the sample file: {e}"))?;
    let tasks = value["tasks"].as_array_mut().ok_or("the sample file has no tasks")?;
    for task in tasks {
        if let Some(due) = task["due_date"].as_str() {
            task["due_date"] = Value::String(move_date(due, days)?);
        }
    }
    Ok(value.to_string())
}

/// Finds the sample's projects, lanes, labels and tasks by the names people see.
struct Index<'a>(&'a Snapshot);

impl Index<'_> {
    fn project(&self, key: &str) -> Result<Uuid, String> {
        self.0.projects.values().find(|p| p.key == key).map(|p| p.id).ok_or_else(|| format!("no project {key}"))
    }

    fn task(&self, reference: &str) -> Result<Uuid, String> {
        let (key, number) = split(reference)?;
        let project = self.project(key)?;
        let task = self.0.tasks.values().find(|t| t.project_id == project && t.number == number);
        task.map(|t| t.id).ok_or_else(|| format!("no task {reference}"))
    }

    /// The first lane of that name in the project.
    fn lane(&self, project: Uuid, name: &str) -> Result<Uuid, String> {
        let lanes = self.0.lanes.values().filter(|l| l.project_id == project && l.name == name);
        let lane = lanes.min_by(|a, b| a.position.cmp(&b.position));
        lane.map(|l| l.id).ok_or_else(|| format!("no lane {name}"))
    }

    fn label(&self, project: Uuid, name: &str) -> Result<Uuid, String> {
        let label = self.0.labels.values().find(|l| l.project_id == project && l.name == name);
        label.map(|l| l.id).ok_or_else(|| format!("no label {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_dates_move_by_whole_days() {
        assert_eq!(move_date("2026-11-17", 18).unwrap(), "2026-12-05");
        assert_eq!(move_date("2026-12-31", 1).unwrap(), "2027-01-01");
        assert_eq!(move_date("2026-12-05", -5).unwrap(), "2026-11-30");
        assert!(move_date("17/11/2026", 1).is_err());
        let file = r#"{"tasks":[{"due_date":"2026-11-17"},{"due_date":null}]}"#;
        let moved: Value = serde_json::from_str(&move_due_dates(file, 18).unwrap()).unwrap();
        assert_eq!(moved["tasks"][0]["due_date"], "2026-12-05");
        assert_eq!(moved["tasks"][1]["due_date"], Value::Null);
    }

    #[test]
    fn task_ids_split_into_key_and_number() {
        assert_eq!(split("WEB-14").unwrap(), ("WEB", 14));
        assert!(split("WEB").is_err());
        assert!(split("WEB-x").is_err());
    }

    #[test]
    fn every_table_names_real_people() {
        let keys: Vec<&str> = PEOPLE.iter().map(|p| p.key).collect();
        let named =
            ASSIGNEES.iter().map(|(_, who)| *who).chain(PINS.iter().map(|(who, _)| *who)).chain(
                NEW_TASKS.iter().flat_map(|t| [t.by, t.assignee]).chain(PEOPLE[1..].iter().map(|p| p.invited_by)),
            );
        for who in named {
            assert!(keys.contains(&who), "{who}");
        }
        // Inviters join before the people they invite.
        for (i, p) in PEOPLE.iter().enumerate().skip(1) {
            let inviter = keys.iter().position(|k| *k == p.invited_by).unwrap();
            assert!(inviter < i, "{} is invited by someone who joins later", p.name);
        }
        let chat = CHANNELS
            .iter()
            .flat_map(|c| std::iter::once(c.by).chain(c.members.iter().copied()))
            .chain(DMS.iter().flat_map(|(a, b)| [*a, *b]))
            .chain(MESSAGES.iter().map(|m| m.by))
            .chain(READS.iter().map(|(who, _)| *who));
        for who in chat {
            assert!(keys.contains(&who), "{who}");
        }
        for (_, i) in READS {
            assert!(*i < MESSAGES.len());
        }
    }

    #[test]
    fn messages_and_pages_name_people_and_pages_by_mention() {
        let client = Client::new("http://localhost:1");
        let people: HashMap<&str, (Client, Uuid)> =
            PEOPLE.iter().enumerate().map(|(i, p)| (p.key, (client.clone(), Uuid::from_u128(i as u128 + 1)))).collect();
        let pages: HashMap<&str, Uuid> = HashMap::from([("d-rel", Uuid::from_u128(50))]);
        let maya = ob_shared::chat::person_mention(Uuid::from_u128(1), "Maya Chen");
        let lina = ob_shared::chat::person_mention(Uuid::from_u128(3), "Lina Saleh");
        let w = |body: &str| written(body, &people, &pages).unwrap();
        assert_eq!(w("@maya can you look"), format!("{maya} can you look"));
        assert_eq!(w("يا @lina"), format!("يا {lina}"));
        assert_eq!(w("@WEB-14 and mail@maya.test"), "@WEB-14 and mail@maya.test");
        let page = ob_shared::chat::doc_mention(Uuid::from_u128(50), "Release checklist");
        assert_eq!(w("steps in @[Release checklist](doc:d-rel)."), format!("steps in {page}."));
        assert_eq!(w("@mayan @"), "@mayan @", "only whole names");
        assert!(written("see @[Gone](doc:d-gone)", &people, &pages).is_err(), "a page the tables don't have");
    }

    #[test]
    fn pages_name_real_pages_people_and_projects() {
        let keys: Vec<&str> = PAGES.iter().map(|p| p.key).collect();
        for (i, page) in PAGES.iter().enumerate() {
            // A parent is made before the pages under it, in the same place.
            if let Some(parent) = page.parent {
                let at = keys.iter().position(|k| *k == parent).unwrap_or_else(|| panic!("{parent}"));
                assert!(at < i, "{} comes before {}", parent, page.key);
                assert_eq!(PAGES[at].project, page.project, "{} is under a page of its own place", page.key);
            }
            // Every page a text mentions is one of these.
            for text in PAGES.iter().map(|p| p.content).chain(MESSAGES.iter().map(|m| m.body)) {
                for (_, tail) in text.match_indices("](doc:").map(|(at, _)| text.split_at(at + 6)) {
                    let key = &tail[..tail.find(')').unwrap()];
                    assert!(keys.contains(&key), "{key}");
                }
            }
            // The person who edited it may edit it: a member for a workspace page, someone with
            // edit rights on the project for a project's page.
            let editor = PEOPLE.iter().find(|p| p.key == page.edited_by).unwrap();
            match page.project {
                None => assert_ne!(editor.role, "guest", "{}", page.key),
                Some(key) => {
                    let role = editor.projects.iter().find(|(k, _)| *k == key).map(|(_, r)| *r);
                    let admin = matches!(editor.role, "owner" | "admin");
                    assert!(
                        admin || matches!(role, Some("editor" | "manager")),
                        "{} can't edit {}",
                        editor.name,
                        page.key
                    );
                }
            }
            // The first draft is a real start of the text, and the edit adds to it.
            let draft = first_draft(page.content);
            assert!(page.content.starts_with(draft) && draft.len() < page.content.len(), "{}", page.key);
        }
        assert_eq!(first_draft("# A\n\nB\n\nC"), "# A\n\nB");
        assert_eq!(first_draft("one"), "one");
    }
}
