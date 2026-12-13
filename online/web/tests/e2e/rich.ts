// The Notion-style boxes (a work item's notes, comments, chat's composer): ProseMirror editors, not
// text fields. What a test writes in one goes in as pasted Markdown, as the editor reads it; what
// one holds is read back a block at a time.
import { expect, type Locator } from '@playwright/test'

/** Writes `markdown` over all that `box` holds, as if pasted. */
export async function write(box: Locator, markdown: string) {
  await box.click()
  await box.press('ControlOrMeta+a')
  if (markdown === '') {
    await box.press('Backspace')
    return
  }
  await box.evaluate((el, text) => {
    const data = new DataTransfer()
    data.setData('text/plain', text)
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  }, markdown)
}

/** The text of each of `box`'s blocks, as it reads. */
export function blocksOf(box: Locator): Promise<string[]> {
  return box.locator(':scope > *').evaluateAll((els) => els.map((el) => (el as HTMLElement).innerText.trim()))
}

/** That `box` holds `text`: plain paragraphs, apart by an empty line. */
export async function holds(box: Locator, text: string) {
  await expect.poll(() => blocksOf(box)).toEqual(text === '' ? [''] : text.split('\n\n'))
}
