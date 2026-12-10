// How Members and a project's Members & access draw a person: their initials, then their name on the
// same line. However little room the table gives the column (a narrow window, a long list of projects in
// the row), the name stays whole beside the initials, never under them.
import { expect, type Locator } from '@playwright/test'

/** Asserts that each of these cells draws its person on one line: the initials, then the whole name. */
export async function onOneLine(cells: Locator) {
  const drawn = await cells.evaluateAll((tds) =>
    tds.map((td) => {
      const initials = td.querySelector('.av')!.getBoundingClientRect()
      const name = td.querySelector('.av ~ [dir="auto"]')!
      const range = document.createRange()
      range.selectNodeContents(name)
      const boxes = [...range.getClientRects()]
      return {
        name: name.textContent,
        lines: new Set(boxes.map((box) => Math.round(box.top))).size,
        afterTheInitials: boxes.every((box) => box.left >= initials.right),
        onTheirLine: boxes.every((box) => box.top < initials.bottom && box.bottom > initials.top),
      }
    }),
  )
  expect(drawn.length, 'people in the table').toBeGreaterThan(0)
  for (const person of drawn) {
    expect(person, `${person.name}`).toEqual({ name: person.name, lines: 1, afterTheInitials: true, onTheirLine: true })
  }
}
