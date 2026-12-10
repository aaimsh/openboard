// Searching by halving.

/** The first of `from` to `to - 1` that passes `test`, or `to` when none does, where `test`, once
 * passed, passes for every one after: found by halving, so `test` runs about log2(to - from)
 * times. */
export function firstWhere(from: number, to: number, test: (i: number) => boolean): number {
  while (from < to) {
    const mid = (from + to) >>> 1
    if (test(mid)) to = mid
    else from = mid + 1
  }
  return from
}
