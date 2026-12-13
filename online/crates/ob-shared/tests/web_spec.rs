//! The rules the web app ports to TypeScript, written out as cases for its tests
//! (`web/tests/spec/`), so they check that it answers as this crate does: the access rule, search
//! folding and scoring, order keys, project keys, chat's names, messages, mentions and live frames,
//! pages' titles, text and times, and API tokens' names and lifetimes. `scripts/web-types.sh` runs
//! this with `OB_SPEC_DIR` set; without it, it does nothing.
use std::path::Path;

use chrono::{DateTime, Utc};
use ob_shared::access::{
    ChannelFacts, DocFacts, all_channel_combinations, all_combinations, all_doc_combinations, can_post,
    channel_visible, doc_level, project_level,
};
use ob_shared::chat::{
    Mention, Named, channel_name, doc_mention, mention_query, message_body, person_mention, plain_text, readable, scan,
    storable, topic,
};
use ob_shared::docs::{doc_content, doc_title};
use ob_shared::fold::fold;
use ob_shared::position::{key_between, spread};
use ob_shared::rules::keys::{normalized_key, parse_ref, suggested_key, unique_key};
use ob_shared::rules::tokens::{DEFAULT_TOKEN_DAYS, MAX_TOKEN_DAYS, MAX_TOKEN_NAME, token_days, token_name};
use ob_shared::search::score::{TaskText, module_matches, project_matches, query_words, score_task};
use ob_shared::wire::Live;
use serde_json::{Value, json};
use uuid::Uuid;

#[test]
fn export_spec() {
    let Some(dir) = std::env::var_os("OB_SPEC_DIR") else { return };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    for (name, cases) in [
        ("access.json", access()),
        ("fold.json", folding()),
        ("position.json", positions()),
        ("keys.json", keys()),
        ("search.json", search()),
        ("chat.json", chat()),
        ("docs.json", docs()),
        ("tokens.json", tokens()),
    ] {
        std::fs::write(dir.join(name), one_case_a_line(&cases) + "\n").unwrap();
    }
}

/// JSON with each case on a line of its own, so a change to a rule shows as the lines it changes.
fn one_case_a_line(value: &Value) -> String {
    match value {
        Value::Array(cases) => {
            let lines: Vec<String> = cases.iter().map(|case| serde_json::to_string(case).unwrap()).collect();
            format!("[\n{}\n]", lines.join(",\n"))
        }
        Value::Object(parts) => {
            let parts: Vec<String> =
                parts.iter().map(|(name, cases)| format!("{}: {}", json!(name), one_case_a_line(cases))).collect();
            format!("{{\n{}\n}}", parts.join(",\n"))
        }
        other => serde_json::to_string(other).unwrap(),
    }
}

/// Every combination of the access matrices with its answer.
fn access() -> Value {
    let projects: Vec<Value> = all_combinations()
        .into_iter()
        .map(|(person, project)| {
            json!({
                "role": person.role,
                "deactivated": person.deactivated,
                "project_role": person.project_role,
                "visibility": project.visibility,
                "archived": project.archived,
                "level": project_level(person, project),
            })
        })
        .collect();
    let channels: Vec<Value> = all_channel_combinations()
        .into_iter()
        .map(|(role, deactivated, c): (_, _, ChannelFacts)| {
            let visible = channel_visible(role, deactivated, c);
            json!({
                "role": role,
                "deactivated": deactivated,
                "kind": c.kind,
                "member": c.member,
                "project_level": c.project_level,
                "visible": visible,
                "can_post": can_post(visible, c.kind, false),
                "can_post_archived": can_post(visible, c.kind, true),
            })
        })
        .collect();
    let docs: Vec<Value> = all_doc_combinations()
        .into_iter()
        .map(|(role, deactivated, d): (_, _, DocFacts)| {
            json!({
                "role": role,
                "deactivated": deactivated,
                "project": d.project,
                "project_archived": d.project_archived,
                "archived": d.archived,
                "level": doc_level(role, deactivated, d),
            })
        })
        .collect();
    json!({ "projects": projects, "channels": channels, "docs": docs })
}

/// Each character of the scripts people write in (and the forms NFKC folds into them) on its
/// own, then words and sentences.
fn folding() -> Value {
    let ranges = [
        (0x20, 0x24F),      // Latin, with its supplements and extensions
        (0x370, 0x3FF),     // Greek
        (0x400, 0x4FF),     // Cyrillic
        (0x600, 0x6FF),     // Arabic
        (0x750, 0x77F),     // Arabic Supplement
        (0x8A0, 0x8FF),     // Arabic Extended-A
        (0x1E00, 0x1EFF),   // Latin Extended Additional
        (0x2000, 0x206F),   // punctuation and spaces
        (0x2100, 0x218F),   // letterlike symbols and number forms
        (0x2460, 0x24FF),   // enclosed alphanumerics
        (0xFB00, 0xFB4F),   // ligatures
        (0xFB50, 0xFDFF),   // Arabic Presentation Forms-A
        (0xFE70, 0xFEFF),   // Arabic Presentation Forms-B
        (0xFF00, 0xFFEF),   // full and half width forms
        (0x1D400, 0x1D4FF), // mathematical letters
        (0x1EE00, 0x1EEFF), // Arabic mathematical letters
    ];
    let mut inputs: Vec<String> =
        ranges.iter().flat_map(|&(from, to)| (from..=to).filter_map(char::from_u32).map(String::from)).collect();
    for text in [
        "مُحَمَّد",
        "عـــربي",
        "أحمد إلى آخر ٱلكتاب",
        "مدرسة",
        "مستشفى",
        "٢٠٢٦ و ۱۲",
        "WEB-12 Ünïcode",
        "ﻻ",
        "تَصميم الصفحة الرئيسية",
        "ΟΔΥΣΣΕΥΣ ΣΑΣ Σ",
        "İstanbul ǅemal ẞtraße",
        "ﬁnal ﬀ Ａｂｃ １２３",
        "e\u{301}cole café",
        "👍🏽 🇸🇦 ❤️ 👩‍💻",
        "Fix the header\u{a0}and\u{2003}footer\u{85}now",
    ] {
        inputs.push(text.to_string());
    }
    let cases: Vec<Value> = inputs.into_iter().map(|text| json!([text, fold(&text)])).collect();
    Value::Array(cases)
}

/// The keys `key_between` makes, as people insert anywhere, at the top and at the bottom, and
/// `spread`'s.
fn positions() -> Value {
    struct XorShift(u64);
    impl XorShift {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }
    let mut between = Vec::new();
    for seed in 1..=4u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut keys: Vec<String> = Vec::new();
        for _ in 0..150 {
            let at = rng.below(keys.len() + 1);
            let lower = at.checked_sub(1).map(|i| keys[i].clone());
            let upper = keys.get(at).cloned();
            let key = key_between(lower.as_deref(), upper.as_deref()).unwrap();
            between.push(json!([lower, upper, key]));
            keys.insert(at, key);
        }
    }
    let mut first = key_between(None, None).unwrap();
    let mut last = first.clone();
    for _ in 0..100 {
        let top = key_between(None, Some(&first)).unwrap();
        between.push(json!([null, first, top]));
        first = top;
        let bottom = key_between(Some(&last), None).unwrap();
        between.push(json!([last, null, bottom]));
        last = bottom;
    }
    for (lower, upper) in
        [("a", "b"), ("a", "a1"), ("az", "b"), ("Zz", "a"), ("0001", "0002"), ("y", "z1"), ("zzzz", "zzzzz")]
    {
        between.push(json!([lower, upper, key_between(Some(lower), Some(upper)).unwrap()]));
    }
    let refused: Vec<Value> = [
        (Some("b"), Some("a")),
        (Some("a"), Some("a")),
        (Some("a0"), None),
        (Some("a-"), None),
        (None, Some("")),
        (Some(""), None),
        (None, Some("é")),
    ]
    .into_iter()
    .filter(|(lower, upper)| key_between(*lower, *upper).is_err())
    .map(|(lower, upper)| json!([lower, upper]))
    .collect();
    let spreads: Vec<Value> = [0, 1, 2, 3, 61, 62, 63, 500].into_iter().map(|n| json!([n, spread(n)])).collect();
    json!({ "between": between, "refused": refused, "spread": spreads })
}

fn keys() -> Value {
    let suggested: Vec<Value> = [
        "Personal Website",
        "website",
        "A b c d e f g",
        "Ремонт",
        "2026 plans",
        "",
        "   ",
        "x",
        "Mobile App 2",
        "the-big_plan",
        "مشروع Web",
        "ab",
        "Q4 roadmap review",
    ]
    .into_iter()
    .map(|name| json!([name, suggested_key(name)]))
    .collect();
    let normalized: Vec<Value> = [" web2 ", "", "TOOLONG", "2WEB", "WE-B", "a", "abcde", "abcdef", "Ab1", " x ", "É"]
        .into_iter()
        .map(|key| json!([key, normalized_key(key).ok()]))
        .collect();
    let taken = ["WEB", "WEB2", "ABCDE", "ABCD2", "ABCD3", "A", "A2"];
    let unique: Vec<Value> = ["APP", "WEB", "ABCDE", "A", "WEB2"]
        .into_iter()
        .map(|wanted| json!([wanted, unique_key(wanted, &|k: &str| taken.contains(&k))]))
        .collect();
    let refs: Vec<Value> = [
        "web-12",
        "WEB-0",
        "WEB12",
        " web-3 ",
        "A-B-4",
        "WEB--1",
        "WEB-1x",
        "WEB-01",
        "-5",
        "TOOLONG-2",
        "WEB-+5",
        "WEB-",
        "WEB-99999999999999999999",
        "WEB-9223372036854775807",
    ]
    .into_iter()
    .map(|text| json!([text, parse_ref(text)]))
    .collect();
    json!({ "taken": taken, "suggested": suggested, "normalized": normalized, "unique": unique, "refs": refs })
}

/// A work item as search sees it: (id, title, notes, labels, module, done).
type Task = (&'static str, &'static str, &'static str, Vec<&'static str>, Option<&'static str>, bool);

fn search() -> Value {
    let words: Vec<Value> = ["header bug", "  WEB-12 ", "", "الدُّخول\u{a0}تسجيل", "a\u{85}b\u{feff}c", "ﬁx"]
        .into_iter()
        .map(|q| json!([q, query_words(q)]))
        .collect();
    // Already folded, as the app passes them.
    let tasks: Vec<Task> = vec![
        ("web-1", "fix the header", "", vec!["bug"], None, false),
        ("web-2", "fix the header", "", vec![], None, false),
        ("web-12", "planning", "the plan", vec![], Some("plans"), false),
        ("web-3", "trip planning", "", vec!["planning"], None, true),
        ("web-4", "anything", "", vec![], None, false),
        ("web-5", "تسجيل الدخول", "", vec![], None, false),
        ("web-6", "re-design (v2): the home page", "notes about launch", vec!["design"], Some("launch"), false),
    ];
    let queries = [
        "header bug",
        "header",
        "bug",
        "website",
        "website anything",
        "WEB-12",
        "web-1",
        "web",
        "plan",
        "lan",
        "الدُّخول",
        "v2",
        "home",
        "design launch",
        "launch",
        "zzz",
    ];
    let mut scores = Vec::new();
    for q in queries {
        let words = query_words(q);
        for (id, title, notes, labels, module, done) in &tasks {
            let text = TaskText {
                id,
                title,
                notes,
                labels: labels.clone(),
                module: *module,
                project_name: "website",
                project_key: "web",
                done: *done,
            };
            scores.push(json!({
                "query": q,
                "task": { "id": id, "title": title, "notes": notes, "labels": labels, "module": module, "done": done },
                "score": score_task(&words, &text),
            }));
        }
    }
    let projects: Vec<Value> = ["web", "website", "site notes", "launch", "web launch", ""]
        .into_iter()
        .map(|q| json!([q, project_matches(&query_words(q), "website", "web", "our site notes")]))
        .collect();
    let modules: Vec<Value> = ["launch web", "web", "launch", "launch zzz", "later", ""]
        .into_iter()
        .map(|q| json!([q, module_matches(&query_words(q), "launch\nthe first release", "website", "web")]))
        .collect();
    json!({ "words": words, "scores": scores, "projects": projects, "modules": modules })
}

/// Channel names, topics and message text as stored (null where refused), and mentions in text:
/// what each one found is (the text it covers, so offsets in bytes or UTF-16 units don't matter),
/// the text as search reads it, as the composer shows it and stores it, and what `@` is typing.
fn chat() -> Value {
    let maya = Uuid::from_u128(7);
    let page = Uuid::from_u128(9);
    let names: Vec<Value> = [
        "  Design Review ",
        "#general",
        "# general",
        "##two",
        "فريق   التصميم",
        "   ",
        "#",
        &"a".repeat(80),
        &"a".repeat(81),
        &"ب".repeat(80),
        &"ب".repeat(81),
        "ÜNÏCODE Name",
        "\u{a0}name\u{85}",
        "MiXeD  Case\tTab",
        "İstanbul",
    ]
    .into_iter()
    .map(|name| json!([name, channel_name(name).ok()]))
    .collect();
    let topics: Vec<Value> = [" Weekly ", "", "\u{85} x \u{a0}", &"x".repeat(250), &"x".repeat(251), &"ت".repeat(251)]
        .into_iter()
        .map(|text| json!([text, topic(text).ok()]))
        .collect();
    let bodies: Vec<Value> =
        ["  \n ", "    let x = 1;\n", "مرحبا  ", " hello all ", "\u{85}hi\u{85}", "a\u{a0}", "\n\nb\n"]
            .into_iter()
            .map(|text| json!([text, message_body(text).ok()]))
            .collect();
    let p = |name: &str| person_mention(maya, name);
    let d = |title: &str| doc_mention(page, title);
    let texts: Vec<String> = vec![
        format!("{} can you look at @WEB-14 and {}?", p("Maya Chen"), d("Release [v2]")),
        format!("شكراً يا {} وانظر @HOME-13.", p("نورة العتيبي")),
        "write to rami@WEB-14.example".into(),
        "@web-14".into(),
        "@WEB-14x".into(),
        "@WEBSITE-1".into(),
        "@[Maya](user:not-a-uuid)".into(),
        "@[Maya](mailto:maya@acme.test)".into(),
        format!("[Maya](user:{maya})"),
        "(@OB-7)".into(),
        format!("```\n{} @WEB-1\n```\nsee `@WEB-2` and @WEB-3 {}", p("Maya"), p("Maya")),
        "it`s @WEB-4".into(),
        "``@WEB-5`` @WEB-6 `".into(),
        "  ```rust\n@WEB-7\n  ```\n@WEB-8".into(),
        "شكراً@WEB-1 ٣@WEB-2 بَ@WEB-3 🙂@WEB-4 _@WEB-5 -@WEB-6".into(),
        "@WEB-1_ @WEB-2٣ @WEB-3ب @WEB-4. @WEB-5🙂".into(),
        "@WEB-0123456789 @WEB-012345678 @A-1 @ABCDE-1 @ABCDEF-1 @9A-1 @AB_C-1".into(),
        format!("@[multi\nline](user:{maya}) @[ok](user:{maya})"),
        format!("@[a](user:{maya}) @[b](doc:{page}) @[c](task:{page}) @[](user:{maya})"),
        format!("{}{}", p("A [team] lead"), p("Maya")),
        format!("see @[shot.png](image:{page}) and @[r.pdf](file:{page}) `@[x](file:{page})` a@[y](image:{page})"),
        format!("@[bad](image:nope) @[](file:{page}) @[صورة.png](image:{page})"),
        "@@WEB-1 @".into(),
        "no mentions".into(),
        // Every way of writing an id that the server reads, and one it doesn't.
        {
            let id = Uuid::from_u128(0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);
            let (h, upper, simple) = (id.to_string(), id.to_string().to_uppercase(), id.simple().to_string());
            format!(
                "@[a](user:{simple}) @[b](user:{{{h}}}) @[c](user:urn:uuid:{h}) @[d](user:URN:UUID:{upper}) \
                 @[e](user:{upper}) @[f](user:{h}x) @[g](doc:{{{upper}}}) @[h](user: {h})"
            )
        },
    ];
    let mention = |m: &Mention| match m {
        Mention::Person { id, name } => json!({ "person": id, "name": name }),
        Mention::Task { key, number } => json!({ "task": key, "number": number }),
        Mention::Doc { id, title } => json!({ "doc": id, "title": title }),
        Mention::File { id, name, image } => json!({ "file": id, "name": name, "image": image }),
    };
    let scans: Vec<Value> = texts
        .iter()
        .map(|text| {
            let found: Vec<Value> =
                scan(text).iter().map(|f| json!([&text[f.range.clone()], mention(&f.mention)])).collect();
            json!([text, found, plain_text(text)])
        })
        .collect();
    let readables: Vec<Value> = texts
        .iter()
        .map(|text| {
            let (shown, named) = readable(text);
            let named: Vec<Value> = named.iter().map(|n| json!([n.shown, n.stored])).collect();
            json!([text, shown, named])
        })
        .collect();
    let sam = Uuid::from_u128(8);
    let sam_lee = Uuid::from_u128(10);
    let picked = vec![
        Named::person(maya, "Maya Chen"),
        Named::person(sam, "Sam"),
        Named::page(page, "خطة"),
        Named::person(sam_lee, "Sam Lee"),
        Named::person(sam_lee, "Sam"),
    ];
    let storables: Vec<Value> = [
        "@Maya Chen and @Sam, see @خطة and @WEB-2. Not @Maya Chenko, `@Sam`, or sam@Sam.",
        "@Sam Lee @Sam @Sam_x @Samٱ @Sam. (@Sam) @Sam🙂",
        "```\n@Sam\n```\n@Sam",
        "شكراً @خطة، @خطةً @Maya Chen\u{a0}x",
        "@Maya Chen",
    ]
    .into_iter()
    .map(|text| json!([text, storable(text, &picked)]))
    .collect();
    let named: Vec<Value> = picked.iter().map(|n| json!([n.shown, n.stored])).collect();
    let queries: Vec<Value> = [
        "hi @ma",
        "hi @",
        "hi @مها",
        "hi @ma x",
        "mail rami@acme",
        "@m",
        "x",
        "",
        "a @b@c",
        "(@ma",
        "_@ma",
        "٣@ma",
        "🙂@ma",
        "line\n@ma",
        "@ma\u{a0}",
        "@ma\u{85}",
        "@WEB-1",
    ]
    .into_iter()
    .map(|before| json!([before, mention_query(before, before.len()).map(|(at, q)| (&before[..at], q))]))
    .collect();
    json!({
        "names": names,
        "topics": topics,
        "bodies": bodies,
        "scans": scans,
        "readable": readables,
        "named": named,
        "storable": storables,
        "queries": queries,
        "lives": lives(),
    })
}

/// Live frames as read (kind and data in, kind and data of what was read out): who is online, who
/// is typing, and who is editing a page, its lease and its text, written every way an id and a time
/// are read, and frames that don't read.
fn lives() -> Value {
    let a = Uuid::from_u128(0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);
    let b = Uuid::from_u128(11);
    let (upper, simple, braced) = (a.to_string().to_uppercase(), a.simple().to_string(), format!("{{{a}}}"));
    let frames = [
        ("online", json!({ "users": [a, b] })),
        ("online", json!({ "users": [] })),
        ("online", json!({ "users": [upper, simple], "more": true })),
        ("online", json!({ "users": ["not-a-uuid"] })),
        ("online", json!({ "users": a })),
        ("online", json!({})),
        ("presence", json!({ "user_id": a, "online": true })),
        ("presence", json!({ "user_id": braced, "online": false })),
        ("presence", json!({ "user_id": a, "online": "yes" })),
        ("presence", json!({ "user_id": a })),
        ("presence", json!({ "user_id": 7, "online": true })),
        ("typing", json!({ "channel_id": b, "user_id": a })),
        ("typing", json!({ "channel_id": b })),
        ("typing", json!({ "channel_id": b, "user_id": null })),
        ("typing", json!({ "channel_id": format!("urn:uuid:{a}"), "user_id": upper, "extra": 1 })),
        ("typing", json!({ "user_id": a })),
        ("typing", Value::Null),
        ("typing", json!("x")),
        ("doc.edit", json!({ "doc_id": b, "editing": true })),
        ("doc.edit", json!({ "doc_id": simple, "editing": false, "more": 1 })),
        ("doc.edit", json!({ "doc_id": b })),
        ("doc.edit", json!({ "doc_id": b, "editing": 1 })),
        ("doc.edit", json!({ "editing": true })),
        ("doc.lease", json!({ "doc_id": b, "user_id": a, "until": "2026-12-10T10:00:30.123456789Z" })),
        ("doc.lease", json!({ "doc_id": b, "user_id": null, "until": null })),
        ("doc.lease", json!({ "doc_id": b })),
        ("doc.lease", json!({ "doc_id": b, "user_id": upper, "until": "2026-12-10 13:00:30.5+03:00" })),
        ("doc.lease", json!({ "doc_id": b, "user_id": a, "until": "soon" })),
        ("doc.lease", json!({ "doc_id": b, "user_id": a, "until": 30 })),
        ("doc.lease", json!({ "doc_id": b, "user_id": "x", "until": null })),
        ("doc.lease", json!({ "user_id": a, "until": null })),
        (
            "doc.frame",
            json!({ "doc_id": b, "user_id": a, "content": "# Plan\n\nمرحبا", "until": "2026-12-10T10:00:30Z" }),
        ),
        ("doc.frame", json!({ "doc_id": b, "content": "" })),
        ("doc.frame", json!({ "doc_id": braced, "content": "x", "until": null, "seq": 4 })),
        ("doc.frame", json!({ "doc_id": b, "content": "x", "until": "2026-12-10t10:00:30.25z" })),
        ("doc.frame", json!({ "doc_id": b, "user_id": null, "content": "x" })),
        ("doc.frame", json!({ "doc_id": b, "user_id": a, "content": 5 })),
        ("doc.frame", json!({ "doc_id": b, "user_id": a })),
        ("doc.frame", json!({ "doc_id": b, "content": "x", "until": "2026-12-10T10:00:30" })),
        ("doc.frame", json!(["x"])),
        ("shrug", json!({ "users": [] })),
        ("", json!({})),
    ];
    let cases: Vec<Value> = frames
        .into_iter()
        .map(|(kind, data)| {
            let live = Live::parse(kind, &data);
            json!([kind, data, live.kind(), live.data()])
        })
        .collect();
    Value::Array(cases)
}

/// Pages' titles and text as stored ([as written, as stored or null, why not or null]), and times
/// as a page's lease carries them: read as serde reads a `DateTime<Utc>` and written back as it
/// writes one (null where it doesn't read).
fn docs() -> Value {
    let stored = |result: Result<String, ob_shared::error::Invalid>| match result {
        Ok(text) => json!([text, null]),
        Err(e) => json!([null, e.message]),
    };
    let case = |text: &str, result: Value| json!([text, result[0], result[1]]);
    let titles: Vec<Value> = [
        "  Team handbook ",
        "   ",
        "",
        "Launch\r\nplan\n",
        "a\rb",
        "\r\n\r\nx\r\n",
        "a\n\n  \nb",
        "\u{85}x\u{a0}y\u{3000}",
        "x\u{2028}y",
        "\u{feff}x",
        "tab\there",
        "خطة الإطلاق",
        &"ب".repeat(200),
        &"ب".repeat(201),
        &"😀".repeat(200),
        &"😀".repeat(201),
        &format!("{}\n{}", "a".repeat(100), "b".repeat(99)),
        &format!("{}\n{}", "a".repeat(100), "b".repeat(100)),
        &format!("  {}  ", "e\u{301}".repeat(100)),
    ]
    .into_iter()
    .map(|t| case(t, stored(doc_title(t))))
    .collect();
    let contents: Vec<Value> =
        ["  # Title\r\n\r\n- one  \n", "", "a\r\r\nb", "\r", "\n\r", "x\r\n\r\n", "ب\r\nج", "\u{2028}\r\n"]
            .into_iter()
            .map(|t| case(t, stored(doc_content(t))))
            .collect();
    let times: Vec<Value> = [
        "2026-12-10T10:00:30Z",
        "2026-12-10T10:00:30.5Z",
        "2026-12-10T10:00:30.1Z",
        "2026-12-10T10:00:30.12Z",
        "2026-12-10T10:00:30.123Z",
        "2026-12-10T10:00:30.010Z",
        "2026-12-10T10:00:30.1234Z",
        "2026-12-10T10:00:30.123456Z",
        "2026-12-10T10:00:30.000001Z",
        "2026-12-10T10:00:30.123456789Z",
        "2026-12-10T10:00:30.000000001Z",
        "2026-12-10T10:00:30.1234567891Z",
        "2026-12-10T10:00:30.000000000000000000001Z",
        "2026-12-10T10:00:30.000Z",
        "2026-12-10T10:00:30.Z",
        "2026-12-10T10:00:30 .5Z",
        "2026-12-10T10:00:30.5 Z",
        "2026-12-10t10:00:30z",
        "2026-12-10 10:00:30Z",
        "2026-12-10\u{3000}10:00:30Z",
        "2026-12-10T10:00:30+03:00",
        "2026-12-10T01:00:30+03:00",
        "2026-12-31T23:30:00-01:00",
        "2026-12-10T10:00:30+0300",
        "2026-12-10T10:00:30 +03:00",
        "2026-12-10T10:00:30+03 00",
        "2026-12-10T10:00:30+03::00",
        "2026-12-10T10:00:30+03",
        "2026-12-10T10:00:30+030",
        "2026-12-10T10:00:30+3:00",
        "2026-12-10T10:00:30+03:00:00",
        "2026-12-10T10:00:30\u{2212}03:30",
        "2026-12-10T10:00:30+00:00",
        "2026-12-10T10:00:30-00:00",
        "2026-12-10T10:00:30+23:59",
        "2026-12-10T10:00:30+24:00",
        "2026-12-10T10:00:30+03:60",
        "2026-12-10T10:00:30UTC",
        "2026-12-10T10:00:30 utc",
        "2026-12-10T10:00:30UTC+01:00",
        "2026-12-10T10:00:30",
        "2026-12-10",
        "",
        "soon",
        " 2026-12-10T10:00:30Z",
        "2026-12-10T10:00:30Z ",
        "2026-12-10T10:00:30Zx",
        "2026 - 12 - 10T 10 : 00 : 30Z",
        "2026-12-10T10:00:30\u{a0}Z",
        "2026-12-10T10:00:30\u{85}Z",
        "2026-12-10T10:00:30\u{feff}Z",
        "2026-1-5T1:2:3Z",
        "99-12-10T10:00:30Z",
        "0099-12-10T10:00:30Z",
        "20261-12-10T10:00:30Z",
        "+2026-12-10T10:00:30Z",
        "+002026-12-10T10:00:30Z",
        "+12026-12-10T10:00:30Z",
        "-0001-12-10T10:00:30Z",
        "-0000-01-01T00:00:00Z",
        "0000-01-01T00:30:00+01:00",
        "9999-12-31T23:30:00-01:00",
        "+262142-12-31T23:59:59Z",
        "+262142-12-31T23:59:59-00:01",
        "+262143-01-01T00:00:00Z",
        "+262143-01-01T00:30:00+01:00",
        "-262144-12-31T23:30:00-01:00",
        "-262143-01-01T00:00:00Z",
        "-262143-01-01T00:00:00+00:01",
        "+99999999999999999999-01-01T00:00:00Z",
        "2024-02-29T00:00:00Z",
        "2026-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2000-02-29T00:00:00Z",
        "2026-04-31T00:00:00Z",
        "2026-13-01T00:00:00Z",
        "2026-00-01T00:00:00Z",
        "2026-12-00T00:00:00Z",
        "2026-12-10T24:00:00Z",
        "2026-12-10T10:60:00Z",
        "2026-12-10T23:59:60Z",
        "2026-12-10T23:59:60.5+01:00",
        "2026-12-31T23:59:60.25-00:30",
        "2026-12-10T10:00:61Z",
        "\u{ff12}\u{ff10}\u{ff12}\u{ff16}-12-10T10:00:30Z",
        "1969-12-31T23:59:59.999999999Z",
    ]
    .into_iter()
    .map(|t| {
        let read = serde_json::from_value::<DateTime<Utc>>(json!(t)).ok();
        json!([t, read.map(|t| serde_json::to_value(t).unwrap())])
    })
    .collect();
    json!({ "titles": titles, "contents": contents, "times": times })
}

/// API tokens: names as the server stores them or refuses them, and the lifetimes it takes (the
/// dialog's choices among them).
fn tokens() -> Value {
    let names: Vec<Value> = [
        "  Claude on my laptop ",
        "",
        "   ",
        "two\nlines",
        "a\rb",
        "Laptop\n",
        "\r\nCI\r\n",
        "\u{85}Night agent\u{a0}",
        "\u{feff}x",
        "x\u{2028}y",
        "tab\there",
        "وكيل المساء",
        &"ع".repeat(MAX_TOKEN_NAME),
        &"ع".repeat(MAX_TOKEN_NAME + 1),
        &"😀".repeat(MAX_TOKEN_NAME),
        &"😀".repeat(MAX_TOKEN_NAME + 1),
        &"x".repeat(MAX_TOKEN_NAME + 1),
        &format!("  {}  ", "a".repeat(MAX_TOKEN_NAME)),
        &"e\u{301}".repeat(MAX_TOKEN_NAME / 2),
        &"e\u{301}".repeat(MAX_TOKEN_NAME / 2 + 1),
    ]
    .into_iter()
    .map(|name| match token_name(name) {
        Ok(stored) => json!([name, stored, null]),
        Err(e) => json!([name, null, e.message]),
    })
    .collect();
    let days: Vec<Value> = [None, Some(-1), Some(0), Some(1), Some(30), Some(90), Some(365), Some(366)]
        .into_iter()
        .map(|d| json!([d, token_days(d).is_ok()]))
        .collect();
    json!({
        "max_name": MAX_TOKEN_NAME,
        "default_days": DEFAULT_TOKEN_DAYS,
        "max_days": MAX_TOKEN_DAYS,
        "names": names,
        "days": days,
    })
}
