/**
 * The fastest of `runs` runs of `fn`, in ms. A bound on the fastest run still fails a quadratic
 * (every run is slow), but not a machine under load (one run is slow, the others are not).
 */
export function fastestOf(fn: () => void, runs = 3): number {
  let best = Number.POSITIVE_INFINITY;
  for (let i = 0; i < runs; i++) {
    const start = performance.now();
    fn();
    best = Math.min(best, performance.now() - start);
  }
  return best;
}

/**
 * How much slower `k` times the work is than the work, as a ratio of best-of-`runs` times: about
 * `k` for a linear algorithm, about `k * k` for a quadratic one. An absolute time depends on the
 * machine (a coverage run with cargo building beside it is several times slower than a quiet one);
 * a ratio between two measurements taken together mostly does not. `make(size)` builds the input
 * and returns the function to time, so building stays out of the measurement. Pick `size` so the
 * small run takes at least a few ms, and assert `ratio < k * 2.5` for a linear algorithm.
 */
export function growthRatio(make: (size: number) => () => void, size: number, k = 4, runs = 3): number {
  const small = make(size);
  const large = make(size * k);
  small();
  large(); // warm up: JIT and caches, before anything is timed
  // Alternating the runs gives both sizes the same share of any burst of load.
  let best = [Number.POSITIVE_INFINITY, Number.POSITIVE_INFINITY];
  for (let i = 0; i < runs; i++) {
    best = [Math.min(best[0] ?? 0, fastestOf(small, 1)), Math.min(best[1] ?? 0, fastestOf(large, 1))];
  }
  // A floor on the divisor: a run under a tenth of a ms is timer noise, not a measurement.
  return (best[1] ?? 0) / Math.max(best[0] ?? 0, 0.1);
}

/** The ratio the tests allow a linear algorithm for a growth of `k`: a quadratic gives about `k * k`. */
export const linearLimit = (k = 4): number => k * 2.5;
