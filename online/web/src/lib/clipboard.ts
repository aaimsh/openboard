// Copying text, such as a link shown once (the prototype's copy()): through the Clipboard API where
// the browser offers it (https, or the page on this computer), and else the older way, through a
// selected field, which also works on a plain-http server on the network.

export const COPIED = 'Copied.'
export const COPY_REFUSED = 'Copy refused by the browser.'

/** Copies `text`; false when the browser refused both ways. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    return copyBySelection(text)
  }
}

function copyBySelection(text: string): boolean {
  const back = document.activeElement
  const field = document.createElement('textarea')
  field.value = text
  // Out of sight and out of the layout, so nothing moves or scrolls while it is there.
  field.style.position = 'fixed'
  field.style.opacity = '0'
  field.style.pointerEvents = 'none'
  document.body.append(field)
  field.select()
  field.setSelectionRange(0, text.length)
  let copied = false
  try {
    copied = document.execCommand('copy')
  } catch {
    copied = false
  }
  field.remove()
  if (back instanceof HTMLElement) back.focus()
  return copied
}
