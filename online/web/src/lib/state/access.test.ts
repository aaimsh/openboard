import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/access.json'
import type { ChannelKind } from '../types/ChannelKind'
import type { ProjectRole } from '../types/ProjectRole'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import {
  allChannelCombinations,
  allCombinations,
  allDocCombinations,
  canCreateChannel,
  canCreateWorkspaceDoc,
  canPost,
  channelVisible,
  checkProjectRole,
  docLevel,
  Level,
  levelName,
  parseLevel,
  projectLevel,
  type ChannelFacts,
  type DocFacts,
} from './access'
import { WORKSPACE_ROLES } from './model'

const { Edit, Manage, View } = Level

function level(role: WorkspaceRole, projectRole: ProjectRole | null, visibility: Visibility): Level {
  return projectLevel({ role, deactivated: false, projectRole }, { visibility, archived: false })
}

describe('the one access rule', () => {
  it('gives each project level by the matrix', () => {
    // owner, admin: any or none -> manage, open or private
    for (const role of ['owner', 'admin'] as const) {
      for (const pr of [null, 'manager', 'editor', 'viewer'] as const) {
        expect(level(role, pr, 'open')).toBe(Manage)
        expect(level(role, pr, 'private')).toBe(Manage)
      }
    }
    // member with a project role: manage / edit / view, open or private
    for (const vis of ['open', 'private'] as const) {
      expect(level('member', 'manager', vis)).toBe(Manage)
      expect(level('member', 'editor', vis)).toBe(Edit)
      expect(level('member', 'viewer', vis)).toBe(View)
    }
    // member, no role: edit on open, none on private
    expect(level('member', null, 'open')).toBe(Edit)
    expect(level('member', null, 'private')).toBe(Level.None)
    // guest: editor / viewer as given, none without a row
    for (const vis of ['open', 'private'] as const) {
      expect(level('guest', 'editor', vis)).toBe(Edit)
      expect(level('guest', 'viewer', vis)).toBe(View)
      expect(level('guest', null, vis)).toBe(Level.None)
    }
    // deactivated: none, whatever else
    for (const [person, project] of allCombinations()) {
      expect(projectLevel({ ...person, deactivated: true }, project)).toBe(Level.None)
    }
    // archived caps edit at view and leaves the rest
    for (const [person, project] of allCombinations()) {
      const open = projectLevel(person, { ...project, archived: false })
      const archived = projectLevel(person, { ...project, archived: true })
      expect(archived).toBe(open === Edit ? View : open)
    }
  })

  it('shows channels by kind, membership and project access', () => {
    const facts = (kind: ChannelKind, member: boolean, projectLevel: Level): ChannelFacts => ({
      kind,
      member,
      projectLevel,
    })
    // Public: everyone but guests, member row or not.
    for (const role of ['owner', 'admin', 'member'] as const) {
      expect(channelVisible(role, false, facts('public', false, Level.None))).toBe(true)
    }
    expect(channelVisible('guest', false, facts('public', false, Level.None))).toBe(false)
    expect(channelVisible('guest', false, facts('public', true, Manage)), 'a row doesn’t let a guest in').toBe(false)
    // A project's channel follows the project, for every role.
    for (const role of WORKSPACE_ROLES) {
      expect(channelVisible(role, false, facts('project', false, Level.None))).toBe(false)
      expect(channelVisible(role, false, facts('project', true, Level.None)), 'a row doesn’t let anyone in').toBe(
        false,
      )
      for (const l of [View, Edit, Manage]) expect(channelVisible(role, false, facts('project', false, l))).toBe(true)
    }
    // Private channels and direct messages: member rows only, even for the owner.
    for (const role of WORKSPACE_ROLES) {
      for (const kind of ['private', 'dm'] as const) {
        expect(channelVisible(role, false, facts(kind, true, Level.None))).toBe(true)
        expect(channelVisible(role, false, facts(kind, false, Manage))).toBe(false)
      }
    }
    // Deactivated: nothing.
    for (const [role, , channel] of allChannelCombinations()) expect(channelVisible(role, true, channel)).toBe(false)
  })

  it('makes an archived project’s channel read-only, and guests create no channels', () => {
    expect(canPost(true, 'project', false)).toBe(true)
    expect(canPost(true, 'project', true)).toBe(false)
    expect(canPost(true, 'public', true), 'only project channels follow an archive').toBe(true)
    expect(canPost(false, 'public', false)).toBe(false)
    expect(canCreateChannel('guest')).toBe(false)
    for (const role of ['owner', 'admin', 'member'] as const) expect(canCreateChannel(role)).toBe(true)
  })

  it('gives pages the workspace role or the project’s level, and archives are read-only', () => {
    const workspace: DocFacts = { project: null, projectArchived: false, archived: false }
    const project = (level: Level): DocFacts => ({ ...workspace, project: level })
    for (const role of ['owner', 'admin', 'member'] as const) expect(docLevel(role, false, workspace)).toBe(Edit)
    expect(docLevel('guest', false, workspace)).toBe(Level.None)
    for (const role of WORKSPACE_ROLES) {
      expect(docLevel(role, false, project(Level.None))).toBe(Level.None)
      expect(docLevel(role, false, project(View))).toBe(View)
      expect(docLevel(role, false, project(Edit))).toBe(Edit)
      expect(docLevel(role, false, project(Manage))).toBe(Edit)
    }
    for (const [role, deactivated, facts] of allDocCombinations()) {
      const live = docLevel(role, deactivated, { ...facts, archived: false, projectArchived: false })
      for (const [archived, projectArchived] of [
        [true, false],
        [false, true],
        [true, true],
      ] as const) {
        expect(docLevel(role, deactivated, { ...facts, archived, projectArchived })).toBe(Math.min(live, View))
      }
    }
    for (const [role, , facts] of allDocCombinations()) expect(docLevel(role, true, facts)).toBe(Level.None)
    expect(canCreateWorkspaceDoc('guest')).toBe(false)
    for (const role of ['owner', 'admin', 'member'] as const) expect(canCreateWorkspaceDoc(role)).toBe(true)
  })

  it('never lets a guest manage a project', () => {
    expect(checkProjectRole('guest', 'manager')).not.toBeNull()
    expect(checkProjectRole('guest', 'editor')).toBeNull()
    expect(checkProjectRole('member', 'manager')).toBeNull()
  })

  it('answers every combination as the server does', () => {
    expect(spec.projects.length).toBe(allCombinations().length)
    for (const c of spec.projects) {
      const got = projectLevel(
        {
          role: c.role as WorkspaceRole,
          deactivated: c.deactivated,
          projectRole: c.project_role as ProjectRole | null,
        },
        { visibility: c.visibility as Visibility, archived: c.archived },
      )
      expect(levelName(got), JSON.stringify(c)).toBe(c.level)
    }
    expect(spec.channels.length).toBe(allChannelCombinations().length)
    for (const c of spec.channels) {
      const facts: ChannelFacts = {
        kind: c.kind as ChannelKind,
        member: c.member,
        projectLevel: parseLevel(c.project_level),
      }
      const visible = channelVisible(c.role as WorkspaceRole, c.deactivated, facts)
      expect(visible, JSON.stringify(c)).toBe(c.visible)
      expect(canPost(visible, facts.kind, false)).toBe(c.can_post)
      expect(canPost(visible, facts.kind, true)).toBe(c.can_post_archived)
    }
    expect(spec.docs.length).toBe(allDocCombinations().length)
    for (const c of spec.docs) {
      const project = c.project === null ? null : parseLevel(c.project)
      const got = docLevel(c.role as WorkspaceRole, c.deactivated, {
        project,
        projectArchived: c.project_archived,
        archived: c.archived,
      })
      expect(levelName(got), JSON.stringify(c)).toBe(c.level)
    }
  })
})
