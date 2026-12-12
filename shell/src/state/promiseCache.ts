// A cache of answers still coming or come, by key: view sources (plugins.ts), plugin images
// (pluginDetails.ts) and remote logos (remotePlugins.ts). The most recently used is kept last and
// the oldest goes past `max`; a failure, or a value `keep` refuses, is not kept, so the next ask
// tries again. A late failure only ever removes its own promise, never a newer one put under the
// same key since. `forgetOn` hooks the cache to what empties it whole (a reconnection), on first use.

export interface PromiseCacheOptions<T> {
  /** Most entries kept; no cap by default. */
  max?: number;
  /** Whether an answer stays cached; all do by default. */
  keep?: (value: T) => boolean;
  /** Called once, at the first ask, with what empties the cache: wire it to its trigger there. */
  forgetOn?: (clear: () => void) => void;
}

export interface PromiseCache<T> {
  /** The cached promise of `key`, else `load()`'s, cached. */
  get(key: string, load: () => Promise<T>): Promise<T>;
  /** Drops every entry whose key `matches`. */
  forget(matches: (key: string) => boolean): void;
  clear(): void;
  readonly size: number;
}

export function createPromiseCache<T>(options: PromiseCacheOptions<T> = {}): PromiseCache<T> {
  const entries = new Map<string, Promise<T>>();
  const max = options.max ?? Number.POSITIVE_INFINITY;
  let hooked = false;

  /** Removes `key` only while it still holds `promise`. */
  const dropOwn = (key: string, promise: Promise<T>) => {
    if (entries.get(key) === promise) entries.delete(key);
  };

  return {
    get(key, load) {
      if (!hooked) {
        hooked = true;
        options.forgetOn?.(() => { entries.clear(); });
      }
      const cached = entries.get(key);
      if (cached) {
        entries.delete(key);
        entries.set(key, cached);
        return cached;
      }
      const loading = load();
      loading.then(
        (value) => { if (options.keep && !options.keep(value)) dropOwn(key, loading); },
        () => { dropOwn(key, loading); },
      );
      entries.set(key, loading);
      while (entries.size > max) {
        const oldest = entries.keys().next();
        if (oldest.done) break;
        entries.delete(oldest.value);
      }
      return loading;
    },
    forget(matches) {
      for (const key of new Set(entries.keys())) if (matches(key)) entries.delete(key);
    },
    clear() {
      entries.clear();
    },
    get size() {
      return entries.size;
    },
  };
}
