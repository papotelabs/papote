// Where unsaved.ts keeps unsaved buffers: the browser's IndexedDB, which holds large texts that
// localStorage cannot. Two object stores: `buffers` (the records) and `index` (each record's key
// and when it was written), so the bound over all is kept without reading every text.

import type { BufferBackend, KeptBuffer } from "./unsaved";

const DB_NAME = "papote-editor";
const BUFFERS = "buffers";
const INDEX = "index";

/** A request's answer, or its error. */
function answer<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => { resolve(req.result); };
    req.onerror = () => { reject(req.error ?? new Error("IndexedDB request failed")); };
  });
}

/** A transaction's end: resolves when it commits, rejects when it fails or is aborted. */
function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => { resolve(); };
    tx.onerror = () => { reject(tx.error ?? new Error("IndexedDB transaction failed")); };
    tx.onabort = () => { reject(tx.error ?? new Error("IndexedDB transaction aborted")); };
  });
}

/** The IndexedDB backend; null where the browser has none (tests, a refused storage). */
export function idbBackend(): BufferBackend | null {
  if (typeof indexedDB === "undefined") return null;
  let db: Promise<IDBDatabase> | null = null;
  const open = (): Promise<IDBDatabase> => {
    db ??= new Promise<IDBDatabase>((resolve, reject) => {
      const req = indexedDB.open(DB_NAME, 1);
      req.onupgradeneeded = () => {
        req.result.createObjectStore(BUFFERS, { keyPath: "key" });
        req.result.createObjectStore(INDEX, { keyPath: "key" });
      };
      req.onsuccess = () => {
        // A newer version asked for elsewhere: this connection lets go rather than block it.
        req.result.onversionchange = () => { req.result.close(); db = null; };
        resolve(req.result);
      };
      req.onerror = () => { reject(req.error ?? new Error("IndexedDB could not be opened")); };
      // Another tab holds an older version open: no waiting on it (tried again at the next use).
      req.onblocked = () => { reject(new Error("IndexedDB is blocked by another tab")); };
    }).catch((error: unknown) => {
      db = null; // Tried again at the next use.
      throw error;
    });
    return db;
  };
  return {
    async get(key) {
      const tx = (await open()).transaction(BUFFERS, "readonly");
      return answer<unknown>(tx.objectStore(BUFFERS).get(key));
    },
    async put(record: KeptBuffer) {
      const tx = (await open()).transaction([BUFFERS, INDEX], "readwrite");
      tx.objectStore(BUFFERS).put(record);
      tx.objectStore(INDEX).put({ key: record.key, at: record.at, path: record.path });
      await done(tx);
    },
    async delete(key) {
      const tx = (await open()).transaction([BUFFERS, INDEX], "readwrite");
      tx.objectStore(BUFFERS).delete(key);
      tx.objectStore(INDEX).delete(key);
      await done(tx);
    },
    async list() {
      const tx = (await open()).transaction(INDEX, "readonly");
      const all = await answer<unknown[]>(tx.objectStore(INDEX).getAll());
      return all.flatMap((v) => {
        const r = v as { key?: unknown; at?: unknown; path?: unknown } | null;
        if (typeof r?.key !== "string" || typeof r.at !== "number") return [];
        return [typeof r.path === "string" ? { key: r.key, at: r.at, path: r.path } : { key: r.key, at: r.at }];
      });
    },
  };
}
