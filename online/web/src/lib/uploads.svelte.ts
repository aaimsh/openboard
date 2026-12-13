// Files on their way to the server from a text being written: each, once the server has it, goes in
// where the caret is then; why one wasn't sent shows as a toast.
import { putFile, refused, upload, type FilePlace, type PutFile } from './files'
import { toasts } from './toasts'

export class Uploads {
  /** What is on its way, by name, to show under the text. */
  list = $state<{ key: number; name: string }[]>([])
  #next = 0
  #gone = false

  /** Whether a file is still on its way. */
  get busy(): boolean {
    return this.list.length > 0
  }

  /** Sends each of `files` to `place` in workspace `ws`; `put` puts each in the text once it is in. */
  send(ws: string, place: FilePlace, files: readonly File[], put: (file: PutFile) => void) {
    for (const file of files) {
      const why = refused(file)
      if (why !== null) {
        toasts.show(why)
        continue
      }
      const key = this.#next++
      this.list = [...this.list, { key, name: file.name }]
      upload(ws, file, place)
        .then(
          (record) => {
            if (!this.#gone) put(putFile(record))
          },
          (error: Error) => {
            if (!this.#gone) toasts.show(`“${file.name}” wasn't added: ${error.message}`)
          },
        )
        .finally(() => {
          this.list = this.list.filter((u) => u.key !== key)
        })
    }
  }

  /** The text is gone: what arrives later goes nowhere. */
  stop() {
    this.#gone = true
  }
}
