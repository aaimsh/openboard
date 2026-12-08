// Ids for records made here. A new work item, label or project gets its id in the browser, so a
// retry after a dropped connection can't make it twice. `crypto.getRandomValues` works on every
// page, unlike `crypto.randomUUID`, which a server reached over plain http on a network doesn't get.

/** A random UUID, version 4. */
export function newId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  bytes[6] = (bytes[6]! & 0x0f) | 0x40
  bytes[8] = (bytes[8]! & 0x3f) | 0x80
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`
}
