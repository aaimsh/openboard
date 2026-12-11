// Dragging a row of a list to a new place with the mouse (a project's pins on Pinned, the projects
// in Manage Projects): where to hold it, where to let go, and lifting it.
import { expect, type Locator, type Page } from '@playwright/test'

export type Point = { x: number; y: number }

/** Two frames: what the page does on the next frame has been done. */
export async function frames(page: Page) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
}

/** Where the pointer takes hold of a row: on its name, away from its buttons. */
export async function holdOf(row: Locator): Promise<Point> {
  const box = (await row.boundingBox())!
  return { x: box.x + 60, y: box.y + box.height / 2 }
}

/** Where a row dropped would go before `row` (`upper`) or after it. */
export async function halfOf(row: Locator, half: 'upper' | 'lower'): Promise<Point> {
  const box = (await row.boundingBox())!
  return { x: box.x + 60, y: box.y + box.height * (half === 'upper' ? 0.25 : 0.75) }
}

/** Presses on a row and moves the mouse a little: the row lifts. */
export async function lift(page: Page, row: Locator) {
  const at = await holdOf(row)
  await page.mouse.move(at.x, at.y)
  await page.mouse.down()
  await page.mouse.move(at.x + 6, at.y + 6, { steps: 2 })
  await expect(page.locator('.lifted')).toBeVisible()
}

/** The copy that follows the pointer is the desktop app's width at most, and under the pointer `at`
 * where it took hold of the row (`holdOf`'s 60 pixels in). */
export async function copyUnder(page: Page, at: Point) {
  const copy = (await page.locator('.lifted').boundingBox())!
  expect(copy.width).toBe(240)
  expect(at.x - copy.x).toBeCloseTo(60, 0)
  expect(at.y).toBeGreaterThan(copy.y)
  expect(at.y).toBeLessThan(copy.y + copy.height)
}
