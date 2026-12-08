// What can be open over the page. One thing at a time: opening one closes the other, and the
// page under it can't be used until it closes.

export type Overlay =
  /** New work item, in `lane` or the project's first To Do lane. */
  { kind: 'new-task'; project: string; lane: string | null }
