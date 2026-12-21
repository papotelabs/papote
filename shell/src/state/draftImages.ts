// The images of each conversation's draft, beside its text (drafts.ts): in memory, per
// conversation, so a reload empties them and the server drops what they had uploaded. Each image
// is read by its first bytes, decoded (one that does not decode is refused), shrunk to 2576 px on
// its longer side, then uploaded alone (`attachment.add`); its thumbnail is uploading, ready or
// failed (wiki: Conversations and agents, "Images in messages"). The socket and the decoder come
// in as ports, so the rules are tested without either.

import type { AttachmentAddParams } from "@bindings/AttachmentAddParams";
import type { AttachmentId } from "@bindings/AttachmentId";
import type { AttachmentInfo } from "@bindings/AttachmentInfo";
import type { ImageMime } from "@bindings/ImageMime";
import { createStore, produce } from "solid-js/store";
import type { ImageCodec } from "./imageCodec";
import { LIMITS, WORDS, dataUrl, fitWithin, sniffMime, toBase64 } from "./images";

/** One image of a draft, as its thumbnail draws it. */
export interface DraftImage {
  /** The shell's own key for it, stable while it uploads. */
  key: string;
  state: "uploading" | "ready" | "failed";
  /** A `data:` URL of what is uploaded (after shrinking); null until it is decoded. */
  src: string | null;
  mime: ImageMime | null;
  width: number;
  height: number;
  /** The server's id, once `attachment.add` answered. */
  attachment: AttachmentId | null;
  /** Why it failed, on the thumbnail. */
  error: string | null;
}

interface DraftState {
  images: DraftImage[];
  /** The last refusal of a paste, drop or pick (not an image, too many, a model that reads none). */
  notice: string | null;
}

export interface DraftImagePorts {
  codec: ImageCodec;
  add(params: AttachmentAddParams): Promise<{ attachment: AttachmentInfo }>;
  remove(attachment: AttachmentId): Promise<unknown>;
  /** A failure of `add` in words for the person. */
  errorText(error: unknown): string;
  /** Images still admitted beyond this draft's own count (a card shares its limit across questions); absent: no other limit. */
  spare?(): number;
}

/** An image already uploaded that comes back into a draft: a queued message's, taken back. */
export interface RestoredImage {
  attachment: AttachmentId;
  mime: ImageMime;
  width: number;
  height: number;
  /** Its `data:` URL when the shell holds it; null draws a blank tile until `showImage`. */
  src: string | null;
}

/** Whether images may be attached now: yes, or no with the words that say why. */
export type Admit = { ok: true } | { ok: false; reason: string };

/** How an image came: a paste ignores what is not an image; a drop or the picker says so. */
export type Source = "paste" | "drop" | "pick";

/** The upload of one image: its bytes as sent, or why it cannot be. */
type Prepared = { ok: true; bytes: Uint8Array; mime: ImageMime; width: number; height: number } | { ok: false; error: string };

/** Decodes the image, shrinks it if its longer side is over the limit, re-encodes it if it must. */
export async function prepareImage(blob: Blob, mime: ImageMime, codec: ImageCodec): Promise<Prepared> {
  const decoded = await codec.decode(blob);
  if (!decoded) return { ok: false, error: WORDS.unreadable };
  try {
    const target = fitWithin(decoded.width, decoded.height);
    const shrunk = target.width !== decoded.width || target.height !== decoded.height;
    if (!shrunk && blob.size <= LIMITS.bytes) {
      return { ok: true, bytes: new Uint8Array(await blob.arrayBuffer()), mime, width: decoded.width, height: decoded.height };
    }
    for (const as of ["image/png", "image/jpeg"] as const) {
      const bytes = await decoded.encode(target.width, target.height, as);
      if (bytes && bytes.length <= LIMITS.bytes) return { ok: true, bytes, mime: as, width: target.width, height: target.height };
    }
    return { ok: false, error: WORDS.tooBig };
  } finally {
    decoded.close();
  }
}

export function createDraftImages(ports: DraftImagePorts) {
  const [drafts, setDrafts] = createStore<Record<string, DraftState | undefined>>({});
  let next = 0;

  const imagesOf = (conversation: string): readonly DraftImage[] => drafts[conversation]?.images ?? [];
  const has = (conversation: string, key: string) => imagesOf(conversation).some((i) => i.key === key);
  const ensure = (conversation: string) => {
    if (!(conversation in drafts)) setDrafts(conversation, { images: [], notice: null });
  };
  const patch = (conversation: string, key: string, change: Partial<DraftImage>) => {
    setDrafts(conversation, "images", (i) => i.key === key, change);
  };
  const setNotice = (conversation: string, notice: string | null) => {
    ensure(conversation);
    setDrafts(conversation, "notice", notice);
  };

  /** Uploads one reserved image; an image removed meanwhile is removed from the server too. */
  async function upload(conversation: string, key: string, blob: Blob, mime: ImageMime): Promise<void> {
    const prepared = await prepareImage(blob, mime, ports.codec).catch((): Prepared => ({ ok: false, error: WORDS.unreadable }));
    if (!has(conversation, key)) return;
    if (!prepared.ok) {
      patch(conversation, key, { state: "failed", error: prepared.error });
      return;
    }
    const data = toBase64(prepared.bytes);
    patch(conversation, key, { src: dataUrl(prepared.mime, data), mime: prepared.mime, width: prepared.width, height: prepared.height });
    try {
      const { attachment } = await ports.add({ conversation, mime: prepared.mime, data, ...(blob instanceof File && blob.name ? { name: blob.name } : {}) });
      if (!has(conversation, key)) {
        void ports.remove(attachment.id).catch(() => undefined);
        return;
      }
      patch(conversation, key, { state: "ready", attachment: attachment.id, mime: attachment.mime, width: attachment.width, height: attachment.height });
    } catch (error) {
      patch(conversation, key, { state: "failed", error: ports.errorText(error) });
    }
  }

  /**
   * Attaches what a paste, drop or pick brought. Refused whole when `admit` says no; a file that
   * is not one of the four types is ignored on a paste and said otherwise; past the limit per
   * message, the rest are refused. Resolves once every upload is settled.
   */
  async function attach(conversation: string, blobs: readonly Blob[], source: Source, admit: Admit): Promise<void> {
    if (blobs.length === 0) return;
    if (!admit.ok) {
      setNotice(conversation, admit.reason);
      return;
    }
    const reads = await Promise.all(blobs.map(async (b) => {
      try {
        return { unreadable: false, mime: sniffMime(new Uint8Array(await b.slice(0, 16).arrayBuffer())) };
      } catch {
        return { unreadable: true, mime: null };
      }
    }));
    const heads = reads.map((r) => r.mime);
    // From here to the reservation nothing waits, so two pastes at once cannot pass the limit.
    let notice: string | null = null;
    if (source !== "paste" && heads.includes(null)) notice = WORDS.notImage;
    if (reads.some((r) => r.unreadable)) notice = WORDS.unreadable;
    const room = Math.min(LIMITS.perMessage - imagesOf(conversation).filter((i) => i.state !== "failed").length, ports.spare?.() ?? Infinity);
    const images = blobs.flatMap((blob, i) => {
      const mime = heads[i];
      return mime ? [{ blob, mime }] : [];
    });
    if (images.length > room) notice = WORDS.tooMany;
    const taken = images.slice(0, Math.max(0, room)).map((img) => ({ ...img, key: `img-${++next}` }));
    setNotice(conversation, notice);
    setDrafts(conversation, "images", produce((list) => {
      for (const t of taken) list.push({ key: t.key, state: "uploading", src: null, mime: t.mime, width: 0, height: 0, attachment: null, error: null });
    }));
    await Promise.all(taken.map((t) => upload(conversation, t.key, t.blob, t.mime)));
  }

  /**
   * Puts images already on the server back into the draft, ready, in order (a queued message
   * taken back). Past the limit per message, the rest are let go on the server and said. Answers
   * the keys given to those kept, in order, for `showImage` once their bytes are read.
   */
  function restore(conversation: string, images: readonly RestoredImage[]): string[] {
    if (images.length === 0) return [];
    ensure(conversation);
    const room = Math.max(0, LIMITS.perMessage - imagesOf(conversation).filter((i) => i.state !== "failed").length);
    const kept = images.slice(0, room).map((img) => ({ ...img, key: `img-${++next}` }));
    for (const extra of images.slice(room)) void ports.remove(extra.attachment).catch(() => undefined);
    if (images.length > room) setNotice(conversation, WORDS.tooMany);
    setDrafts(conversation, "images", produce((list) => {
      for (const k of kept) {
        list.push({ key: k.key, state: "ready", src: k.src, mime: k.mime, width: k.width, height: k.height, attachment: k.attachment, error: null });
      }
    }));
    return kept.map((k) => k.key);
  }

  /** The ✕: takes the image out of the draft, and off the server once it is there. */
  function remove(conversation: string, key: string): void {
    const image = imagesOf(conversation).find((i) => i.key === key);
    if (!image) return;
    setDrafts(conversation, "images", (list) => list.filter((i) => i.key !== key));
    // Best effort: an unsent image the server keeps is dropped by it after 24 hours.
    if (image.attachment) void ports.remove(image.attachment).catch(() => undefined);
  }

  return {
    imagesOf,
    noticeOf: (conversation: string): string | null => drafts[conversation]?.notice ?? null,
    setNotice,
    attach,
    restore,
    /** Draws a restored image's thumbnail once its bytes are read (`attachment.get`). */
    showImage: (conversation: string, key: string, src: string) => {
      if (has(conversation, key)) patch(conversation, key, { src });
    },
    remove,
    /** Whether an image is still uploading: Send waits for it. */
    uploading: (conversation: string) => imagesOf(conversation).some((i) => i.state === "uploading"),
    /** The ready images, in order: what Send sends. */
    ready: (conversation: string) => imagesOf(conversation).filter((i): i is DraftImage & { attachment: AttachmentId } => i.state === "ready" && i.attachment !== null),
    /** A deleted conversation's draft, once its undo window is over: its images are let go (the server dropped them with it). */
    drop: (conversation: string) => {
      setDrafts(conversation, undefined);
    },
    /** After a send: the draft starts again empty (the sent images belong to the message now). */
    clear: (conversation: string) => { setDrafts(conversation, { images: [], notice: null }); },
    /**
     * After a send: the images it took leave the draft (they belong to the message now); one
     * attached while it was being sent stays.
     */
    sent: (conversation: string, keys: ReadonlySet<string>) => {
      if (!(conversation in drafts)) return;
      setDrafts(conversation, { images: imagesOf(conversation).filter((i) => !keys.has(i.key)), notice: null });
    },
  };
}

export type DraftImages = ReturnType<typeof createDraftImages>;
