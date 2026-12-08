/** A value a rule refuses, in the server's words (ob_shared::Invalid). */
export class Invalid extends Error {
  readonly field: string | undefined

  constructor(message: string, field?: string) {
    super(message)
    this.name = 'Invalid'
    this.field = field
  }
}
