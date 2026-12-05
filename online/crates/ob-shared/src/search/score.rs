//! Cmd-K search scoring, the Mac app's table over folded text.
//!
//! The query is split into words. A task matches when every word is found somewhere on it: its
//! title, notes, id (`WEB-12`), labels, module, or its project's name and key. At least one word
//! has to hit the task itself, so typing a project name lists the project, not all of its tasks.
//! Ranked: an exact id first, then titles that start with a word, then titles that contain it, then
//! labels, modules and notes. Open work gets a small lift.
use crate::fold::fold;

/// Projects and modules are capped at this many each; tasks at the caller's limit.
pub const MAX_OTHER_RESULTS: usize = 8;

pub fn query_words(query: &str) -> Vec<String> {
    fold(query).split_whitespace().map(str::to_string).collect()
}

/// A task's text, already folded.
#[derive(Clone, Debug, Default)]
pub struct TaskText<'a> {
    /// `web-12`.
    pub id: &'a str,
    pub title: &'a str,
    pub notes: &'a str,
    pub labels: Vec<&'a str>,
    pub module: Option<&'a str>,
    pub project_name: &'a str,
    pub project_key: &'a str,
    pub done: bool,
}

fn in_project(word: &str, name: &str, key: &str) -> bool {
    name.contains(word) || key.contains(word)
}

pub fn score_task(words: &[String], task: &TaskText<'_>) -> Option<i64> {
    if words.is_empty() {
        return None;
    }
    let mut score = 0;
    let mut hits_task = false;
    for word in words {
        let word = word.as_str();
        let hit = if task.id == word {
            100
        } else if task.id.starts_with(word) && word.contains('-') {
            80
        } else if task.title.starts_with(word) {
            40
        } else if task.title.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word)) {
            30
        } else if task.title.contains(word) {
            20
        } else if task.labels.iter().any(|label| label.contains(word)) {
            12
        } else if task.module.is_some_and(|name| name.contains(word)) {
            10
        } else if task.notes.contains(word) {
            6
        } else if in_project(word, task.project_name, task.project_key) {
            1
        } else {
            return None;
        };
        hits_task |= hit > 1;
        score += hit;
    }
    if !hits_task {
        return None;
    }
    if !task.done {
        score += 5;
    }
    Some(score)
}

/// Every word is in the project's name, key or notes.
pub fn project_matches(words: &[String], name: &str, key: &str, notes: &str) -> bool {
    !words.is_empty() && words.iter().all(|w| in_project(w, name, key) || notes.contains(w.as_str()))
}

/// Some word is in the module, and every word is in the module or its project.
pub fn module_matches(words: &[String], text: &str, project_name: &str, project_key: &str) -> bool {
    words.iter().any(|w| text.contains(w.as_str()))
        && words.iter().all(|w| text.contains(w.as_str()) || in_project(w, project_name, project_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task<'a>(id: &'a str, title: &'a str, notes: &'a str) -> TaskText<'a> {
        TaskText { id, title, notes, project_name: "website", project_key: "web", ..Default::default() }
    }

    #[test]
    fn search_matches_every_word_and_needs_one_hit_on_the_task() {
        let words = query_words("header bug");
        let t = TaskText { labels: vec!["bug"], ..task("web-1", "fix the header", "") };
        assert!(score_task(&words, &t).is_some());
        assert!(score_task(&words, &task("web-2", "fix the header", "")).is_none(), "bug is nowhere");
        // A project word alone lists the project, not its tasks.
        assert!(score_task(&query_words("website"), &task("web-3", "anything", "")).is_none());
        assert!(score_task(&query_words("website anything"), &task("web-3", "anything", "")).is_some());
        assert!(project_matches(&query_words("web"), "website", "web", ""));
        assert!(module_matches(&query_words("launch web"), "launch", "website", "web"));
        assert!(!module_matches(&query_words("web"), "launch", "website", "web"));
        assert!(score_task(&[], &task("web-1", "x", "")).is_none());
    }

    #[test]
    fn search_ranks_ids_then_titles_then_labels_modules_and_notes() {
        let w = |q: &str| query_words(q);
        let id = score_task(&w("WEB-12"), &task("web-12", "x", "")).unwrap();
        let id_prefix = score_task(&w("web-1"), &task("web-12", "x", "")).unwrap();
        let starts = score_task(&w("plan"), &task("web-1", "planning", "")).unwrap();
        let word = score_task(&w("plan"), &task("web-1", "trip planning", "")).unwrap();
        let inside = score_task(&w("lan"), &task("web-1", "planning", "")).unwrap();
        let label = score_task(&w("plan"), &TaskText { labels: vec!["planning"], ..task("web-1", "x", "") }).unwrap();
        let module = score_task(&w("plan"), &TaskText { module: Some("plans"), ..task("web-1", "x", "") }).unwrap();
        let notes = score_task(&w("plan"), &task("web-1", "x", "the plan")).unwrap();
        let ranks = [id, id_prefix, starts, word, inside, label, module, notes];
        assert!(ranks.windows(2).all(|p| p[0] > p[1]), "{ranks:?}");
        let done = score_task(&w("plan"), &TaskText { done: true, ..task("web-1", "plan", "") }).unwrap();
        assert!(done < starts, "open work first");
        // Arabic, folded on both sides.
        let ar = fold("تسجيل الدخول");
        assert!(score_task(&w("الدُّخول"), &task("web-1", &ar, "")).is_some());
    }
}
