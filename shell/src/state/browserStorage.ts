// What the shell keeps per machine in the browser's localStorage (the theme, the conversation
// list's sort and order), read and written without ever throwing: a webview with storage
// disabled throws on the mere access, and a full or refused storage throws on a write.

export function browserStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** The tab's sessionStorage, which a reload keeps and another tab does not share; null when refused. */
export function tabStorage(): Storage | null {
  try {
    return typeof sessionStorage === "undefined" ? null : sessionStorage;
  } catch {
    return null;
  }
}

/** The text stored under `key`; null when absent or unreadable. */
export function readStored(key: string, store: Storage | null = browserStorage()): string | null {
  try {
    return store?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

/** Stores `value` under `key` (null removes it). Answers false when it could not be saved. */
export function writeStored(key: string, value: string | null, store: Storage | null = browserStorage()): boolean {
  if (!store) return false;
  try {
    if (value === null) store.removeItem(key);
    else store.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

/** The JSON stored under `key`, parsed; undefined when absent, unreadable or not JSON. */
export function readStoredJson(key: string, store: Storage | null = browserStorage()): unknown {
  const raw = readStored(key, store);
  if (raw === null) return undefined;
  try {
    return JSON.parse(raw) as unknown;
  } catch {
    return undefined;
  }
}
