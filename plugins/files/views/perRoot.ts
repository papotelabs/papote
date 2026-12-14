// What each root of the Files tab keeps of its own (root.ts): the root shown has its value in
// use, the others are kept aside here by root key until shown again, or forgotten when gone.

export class PerRoot<T> {
  private readonly kept = new Map<string, T>();
  private readonly fresh: () => T;

  /** `fresh` makes the value of a root never shown before. */
  constructor(fresh: () => T) {
    this.fresh = fresh;
  }

  /** The tab shows `to` instead of `from`, whose value was `current`: answers `to`'s, kept or fresh. */
  swap(from: string, current: T, to: string): T {
    this.kept.set(from, current);
    const next = this.kept.get(to) ?? this.fresh();
    this.kept.delete(to);
    return next;
  }

  /** The value kept for a root not shown. */
  get(key: string): T | undefined {
    return this.kept.get(key);
  }

  /** Changes the value kept for a root not shown, if it has one. */
  update(key: string, change: (value: T) => void): void {
    const value = this.kept.get(key);
    if (value !== undefined) change(value);
  }

  set(key: string, value: T): void {
    this.kept.set(key, value);
  }

  /** Forgets a root not shown (gone). */
  forget(key: string): void {
    this.kept.delete(key);
  }
}
