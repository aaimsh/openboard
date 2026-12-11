import { describe, expect, it } from 'vitest'
import { movablePins, pinTitle } from './pinned'
import { standInPinId } from './state/ops'
import { pinnedByProject } from './state/query'
import { module, OWNER, pin, uid, WEB, world } from './state/fixtures'

describe('Pinned', () => {
  it("names each pin by its work item's title or its module's name, and moves only pins the server has made", () => {
    const snap = world(OWNER)
    snap.modules = { [uid(601)]: module(601, WEB, 'Launch', 'a') }
    snap.pins = {
      [uid(901)]: pin(901, WEB, 11, 'task', 'a'),
      [uid(902)]: pin(902, WEB, 601, 'module', 'b'),
      // Pinned a moment ago: the server hasn't named it yet.
      [standInPinId(uid(12))]: { ...pin(0, WEB, 12, 'task', 'c'), id: standInPinId(uid(12)) },
    }
    const [group] = pinnedByProject(snap)
    expect(group!.pins.map(pinTitle)).toEqual(['Header', 'Launch', 'Footer'])
    expect(movablePins(group!.pins)).toEqual([uid(901), uid(902)])
  })
})
