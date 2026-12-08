// The bytes of sent images, from `attachment.get`, kept as `data:` URLs (the page's policy has no
// `blob:`) in a small cache: a message scrolled back into view does not ask again, and two views
// of one image share one request. Least recently used goes first past a total size, or past a
// number of entries (a `gone` one weighs nothing, but counts). An image the server no longer has
// is remembered as gone; any other failure is not kept, so a later view asks again.

import type { AttachmentGetResult } from "@bindings/AttachmentGetResult";
import { RpcFailure, codes } from "../api/rpc";
import { isRecord } from "../api/patch";
import { dataUrl } from "./images";

/** What a view gets: the image, or that it is gone, or that it could not be fetched now. */
export type Loaded = { kind: "ready"; src: string } | { kind: "gone" } | { kind: "failed" };

/** Characters of `data:` URLs kept at most: about 48 MB of text, some seven large images. */
export const CACHE_LIMIT = 48 * 1024 * 1024;

/** Entries kept at most, whatever their size: what bounds the `gone` ones. */
export const CACHE_ENTRIES = 2000;

export type FetchImage = (conversation: string, attachment: string) => Promise<AttachmentGetResult>;

export function createAttachmentCache(fetchImage: FetchImage, limit: number = CACHE_LIMIT, entries: number = CACHE_ENTRIES) {
  /** Settled entries, oldest use first (a Map keeps insertion order). */
  const kept = new Map<string, Loaded & { kind: "ready" | "gone" }>();
  const pending = new Map<string, Promise<Loaded>>();
  let size = 0;

  const weigh = (entry: Loaded) => (entry.kind === "ready" ? entry.src.length : 0);

  function keep(attachment: string, entry: Loaded & { kind: "ready" | "gone" }): void {
    const old = kept.get(attachment);
    if (old) {
      size -= weigh(old);
      kept.delete(attachment);
    }
    if (weigh(entry) > limit) return;
    kept.set(attachment, entry);
    size += weigh(entry);
    for (const [id, e] of kept) {
      if (size <= limit && kept.size <= entries) break;
      kept.delete(id);
      size -= weigh(e);
    }
  }

  async function load(conversation: string, attachment: string): Promise<Loaded> {
    try {
      const result: unknown = await fetchImage(conversation, attachment);
      const src = isRecord(result) ? dataUrl(result.mime, result.data) : null;
      return src ? { kind: "ready", src } : { kind: "failed" };
    } catch (error) {
      return error instanceof RpcFailure && error.code === codes.notFound ? { kind: "gone" } : { kind: "failed" };
    }
  }

  return {
    /** The image, from the cache or one request shared by every caller meanwhile. */
    get(conversation: string, attachment: string): Promise<Loaded> {
      const hit = kept.get(attachment);
      if (hit) {
        // Used again: to the newest end.
        kept.delete(attachment);
        kept.set(attachment, hit);
        return Promise.resolve(hit);
      }
      const waiting = pending.get(attachment);
      if (waiting) return waiting;
      const p = load(conversation, attachment).then((entry) => {
        pending.delete(attachment);
        if (entry.kind !== "failed") keep(attachment, entry);
        return entry;
      });
      pending.set(attachment, p);
      return p;
    },
    /** Seeds an image the shell already holds (the composer's, once sent). */
    put(attachment: string, src: string): void {
      keep(attachment, { kind: "ready", src });
    },
    /** Characters kept, for the tests. */
    size: () => size,
    has: (attachment: string) => kept.has(attachment),
  };
}

export type AttachmentCache = ReturnType<typeof createAttachmentCache>;
