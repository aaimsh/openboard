// Code loaded when it is first used, as a chunk of its own (a screen most visits never open). Until
// it has come it is null; a load that failed (the connection dropped, or the server was updated and
// has other chunks now) is tried again a few seconds later.
export const RETRY_AFTER = 3_000

export class Lazy<T> {
  #value = $state.raw<T | null>(null)
  /** Counts failed loads, so what asked is asked again. */
  #failures = $state(0)
  #loading = false
  readonly #load: () => Promise<T>

  constructor(load: () => Promise<T>) {
    this.#load = load
  }

  /** What was loaded, or null while it loads (asking starts it). */
  get(): T | null {
    void this.#failures
    if (this.#value === null && !this.#loading) {
      this.#loading = true
      this.#load().then(
        (value) => {
          this.#value = value
        },
        () => {
          setTimeout(() => {
            this.#loading = false
            this.#failures++
          }, RETRY_AFTER)
        },
      )
    }
    return this.#value
  }
}
