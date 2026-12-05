//! Applying events to a snapshot. A pure function: the client's store and the server's tests use
//! the same code, and `snapshot + later events == later snapshot`.
use uuid::Uuid;

use crate::records::{
    AccessChange, Deleted, InviteRecord, LabelRecord, LaneRecord, MemberChange, ModuleRecord, PinRecord,
    ProjectMemberRecord, ProjectRecord, Snapshot, TaskRecord, WorkspaceRecord,
};
use crate::wire::{EventEnvelope, EventKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    Done,
    /// Already applied, or not this build's business.
    Ignored,
    /// Access to a project was granted: fetch its bundle.
    NeedsProject(Uuid),
    /// Too much changed at once (an import), or what this person may see changed in a way
    /// events don't carry (their own role, the people they may see): reload the snapshot.
    NeedsResync,
    /// The data did not have the expected shape: reload the snapshot.
    Malformed(String),
}

fn data<T: serde::de::DeserializeOwned>(ev: &EventEnvelope) -> Result<T, Applied> {
    serde_json::from_value(ev.data.clone()).map_err(|e| Applied::Malformed(format!("{}: {e}", ev.kind)))
}

pub fn apply(snap: &mut Snapshot, ev: &EventEnvelope) -> Applied {
    if ev.seq <= snap.head_seq {
        return Applied::Ignored;
    }
    let result = apply_kind(snap, ev).unwrap_or_else(|e| e);
    snap.head_seq = ev.seq;
    result
}

fn apply_kind(snap: &mut Snapshot, ev: &EventEnvelope) -> Result<Applied, Applied> {
    use EventKind as K;
    match ev.event_kind() {
        K::WorkspaceUpdated => snap.workspace = data::<WorkspaceRecord>(ev)?,
        K::MemberJoined | K::MemberUpdated => {
            let m: MemberChange = data(ev)?;
            // A new role of one's own changes what one may see everywhere (people, invites).
            let my_role_changed =
                m.user_id == snap.me && snap.people.get(&m.user_id).is_some_and(|p| p.role != m.person.role);
            snap.people.insert(m.user_id, m.person);
            if my_role_changed {
                return Ok(Applied::NeedsResync);
            }
        }
        K::AccessPeopleChanged => {
            let a: crate::records::UserRef = data(ev)?;
            return Ok(if a.user_id == snap.me { Applied::NeedsResync } else { Applied::Ignored });
        }
        K::InviteCreated | K::InviteUpdated => {
            let i: InviteRecord = data(ev)?;
            snap.invites.insert(i.id, i);
        }
        K::AccessProjectGranted => {
            let a: AccessChange = data(ev)?;
            if a.user_id == snap.me {
                return Ok(Applied::NeedsProject(a.project_id));
            }
            return Ok(Applied::Ignored);
        }
        K::AccessProjectRevoked => {
            let a: AccessChange = data(ev)?;
            if a.user_id == snap.me {
                remove_project(snap, a.project_id);
            }
        }
        K::ProjectCreated | K::ProjectUpdated => {
            let p: ProjectRecord = data(ev)?;
            snap.projects.insert(p.id, p);
        }
        K::ProjectDeleted => remove_project(snap, data::<Deleted>(ev)?.id),
        K::ProjectMemberSet => {
            let m: ProjectMemberRecord = data(ev)?;
            snap.project_members.retain(|x| !(x.project_id == m.project_id && x.user_id == m.user_id));
            snap.project_members.push(m);
            snap.project_members.sort();
        }
        K::ProjectMemberRemoved => {
            let m: AccessChange = data(ev)?;
            snap.project_members.retain(|x| !(x.project_id == m.project_id && x.user_id == m.user_id));
        }
        K::LaneCreated | K::LaneUpdated => {
            let l: LaneRecord = data(ev)?;
            snap.lanes.insert(l.id, l);
        }
        K::LaneDeleted => {
            snap.lanes.remove(&data::<Deleted>(ev)?.id);
        }
        K::LabelCreated | K::LabelUpdated => {
            let l: LabelRecord = data(ev)?;
            snap.labels.insert(l.id, l);
        }
        K::LabelDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.labels.remove(&id);
            for t in snap.tasks.values_mut() {
                t.label_ids.retain(|l| *l != id);
            }
        }
        K::ModuleCreated | K::ModuleUpdated => {
            let m: ModuleRecord = data(ev)?;
            snap.modules.insert(m.id, m);
        }
        K::ModuleDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.modules.remove(&id);
            snap.pins.retain(|_, p| p.item_id != id);
            for t in snap.tasks.values_mut() {
                if t.module_id == Some(id) {
                    t.module_id = None;
                }
            }
        }
        K::TaskCreated | K::TaskUpdated => {
            let t: TaskRecord = data(ev)?;
            snap.tasks.insert(t.id, t);
        }
        K::TaskDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.tasks.remove(&id);
            snap.pins.retain(|_, p| p.item_id != id);
        }
        K::PinCreated => {
            let p: PinRecord = data(ev)?;
            snap.pins.insert(p.id, p);
        }
        K::PinDeleted => {
            snap.pins.remove(&data::<Deleted>(ev)?.id);
        }
        K::ImportDone => return Ok(Applied::NeedsResync),
        K::Unknown => return Ok(Applied::Ignored),
    }
    Ok(Applied::Done)
}

fn remove_project(snap: &mut Snapshot, id: Uuid) {
    snap.projects.remove(&id);
    snap.project_members.retain(|m| m.project_id != id);
    snap.lanes.retain(|_, x| x.project_id != id);
    snap.labels.retain(|_, x| x.project_id != id);
    snap.modules.retain(|_, x| x.project_id != id);
    snap.tasks.retain(|_, x| x.project_id != id);
    snap.pins.retain(|_, x| x.project_id != id);
    for invite in snap.invites.values_mut() {
        invite.projects.retain(|p| p.project_id != id);
    }
}

/// Adds a project bundle fetched after access was granted.
pub fn add_bundle(snap: &mut Snapshot, bundle: crate::records::ProjectBundle) {
    let id = bundle.project.id;
    remove_project(snap, id);
    snap.projects.insert(id, bundle.project);
    snap.project_members.extend(bundle.project_members);
    snap.project_members.sort();
    snap.lanes.extend(bundle.lanes.into_iter().map(|x| (x.id, x)));
    snap.labels.extend(bundle.labels.into_iter().map(|x| (x.id, x)));
    snap.modules.extend(bundle.modules.into_iter().map(|x| (x.id, x)));
    snap.tasks.extend(bundle.tasks.into_iter().map(|x| (x.id, x)));
}
