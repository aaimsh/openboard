//! One thing open over the window at a time: the command bar, a sheet or a dialog. Opening one
//! closes the rest (the rule from the Mac app's `AppModel.opened`).
use chrono::{DateTime, Utc};
use ob_shared::model::TokenScope;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    Palette,
    /// The new work item sheet for a project, optionally with its lane chosen.
    NewTask {
        project: Uuid,
        lane: Option<Uuid>,
    },
    /// A work item's sheet.
    Task(Uuid),
    NewProject,
    /// A notes save conflicted; both texts are kept.
    NotesConflict {
        task: Uuid,
        mine: String,
        theirs: String,
        theirs_version: i64,
    },
    /// The invite dialog: role, projects, how many uses.
    Invite,
    /// A new invite link, shown once (the server keeps only its hash).
    InviteReady {
        link: String,
    },
    /// A new password reset link for someone, shown once.
    ResetReady {
        user: Uuid,
        link: String,
    },
    /// The new channel dialog: name, topic, public or private, and a private one's members.
    NewChannel,
    /// Choosing whom to message.
    NewDm,
    /// A private channel's members: who is in it, adding people, leaving.
    ChannelMembers(Uuid),
    /// A channel's name and topic.
    EditChannel(Uuid),
    /// A page's revisions, with Restore.
    History(Uuid),
    /// A page save conflicted; both texts are kept until the person picks.
    DocConflict {
        doc: Uuid,
        mine: String,
        theirs: String,
        theirs_version: i64,
        /// Who saved the current text.
        by: Option<Uuid>,
    },
    /// Typed text that couldn't be saved, and why: shown so it can be copied.
    DocUnsaved {
        doc: Uuid,
        mine: String,
        why: String,
    },
    /// Where a page goes: the top of its place, or under another of its pages.
    MoveDoc(Uuid),
    /// A project's name, key, notes and icon.
    ProjectSettings(Uuid),
    /// A project's icon picker, under its icon in the project's header: each pick is saved.
    ProjectIcon(Uuid),
    /// The theme editor beside the sidebar: each change shows at once and is saved on closing.
    Theme(Uuid),
    /// Every project the person can see: drag to reorder, archive, restore, delete.
    ManageProjects,
    /// "Delete …?" for a project; `from_manage` goes back to Manage Projects after.
    DeleteProject {
        id: Uuid,
        from_manage: bool,
    },
    /// An export file being imported: Merge or Replace All, and then what came in.
    Import,
    /// The New API Token dialog: a name, what it may do, when it expires.
    NewToken,
    /// A new API token, shown once (the server keeps only its hash), with how to sign in `ob`
    /// with it.
    TokenReady {
        name: String,
        secret: Secret,
        scope: TokenScope,
        /// `None`: never expires.
        expires_at: Option<DateTime<Utc>>,
    },
    /// Quit, Sign Out or closing the window, waiting for the last changes to reach the server
    /// ("Saving…"), or asking whether to go anyway.
    Leaving,
}

/// A secret shown once, such as a new API token: kept out of logs and test output.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

impl Overlay {
    /// Opens over a window that isn't dimmed, so what it changes shows (the Mac app's popovers).
    pub fn is_popover(&self) -> bool {
        matches!(self, Overlay::ProjectIcon(_) | Overlay::Theme(_))
    }
}

#[derive(Debug, Default)]
pub struct Overlays {
    open: Option<Overlay>,
}

impl Overlays {
    /// Opens `overlay`, closing whatever was open.
    pub fn open(&mut self, overlay: Overlay) {
        self.open = Some(overlay);
    }

    /// Opens `overlay`, or closes it if it is the one open.
    pub fn toggle(&mut self, overlay: Overlay) {
        if self.open.as_ref() == Some(&overlay) { self.open = None } else { self.open = Some(overlay) }
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn current(&self) -> Option<&Overlay> {
        self.open.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_one_closes_the_other() {
        let mut o = Overlays::default();
        o.open(Overlay::Palette);
        o.open(Overlay::NewProject);
        assert_eq!(o.current(), Some(&Overlay::NewProject));
        o.toggle(Overlay::NewProject);
        assert_eq!(o.current(), None);
    }
}
