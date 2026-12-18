// The files of each conversation's draft that are not images (any type), beside its images
// (draftImages.ts): in memory, per conversation, as the images are. Each is announced to the server
// (`attachment.addFile`, which answers the name it keeps), then sent in parts of at most 4 MiB, in
// order, each at the offset the last one reached (`attachment.addFilePart`); it is ready once the
// server says it is complete, and Send waits until then. A file over 50 MB is refused before any
// upload. The socket comes in as a port, so the rules are tested without it.

import type { AttachmentAddFileParams } from "@bindings/AttachmentAddFileParams";
import type { AttachmentAddFilePartParams } from "@bindings/AttachmentAddFilePartParams";
import type { AttachmentAddFileResult } from "@bindings/AttachmentAddFileResult";
import type { AttachmentId } from "@bindings/AttachmentId";
import type { FileUpload } from "@bindings/FileUpload";
import { createStore, produce } from "solid-js/store";
import { fwt } from "./fileStrings";
import { toBase64 } from "./images";

/** The server's limits on a file. */
export const FILE_LIMITS = {
  /** Bytes of one file: 52428800 (50 MB), as `attachment.addFile` takes. */
  bytes: 52_428_800,
  /** Bytes of one part, decoded: 4 MiB, as `attachment.addFilePart` takes. */
  part: 4 * 1024 * 1024,
  /** Files of one message: 20, as the server takes (a failed one is not sent, so it does not count). */
  count: 20,
} as const;

/** One file of a draft, as its chip draws it. */
export interface DraftFile {
  /** The shell's own key for it, stable while it uploads. */
  key: string;
  state: "uploading" | "ready" | "failed";
  /** The name the server keeps once it answered; the file's own until then. */
  name: string;
  /** Size in bytes. */
  size: number;
  /** The bytes the server has received so far. */
  received: number;
  /** The server's id, once `attachment.addFile` answered. */
  attachment: AttachmentId | null;
  /** Where it is placed, relative to the working folder; null until the server answered. */
  path: string | null;
  /** Why it failed, on the chip. */
  error: string | null;
}

/** A file already uploaded that comes back into a draft: a queued message's, taken back. */
export interface RestoredFile {
  attachment: AttachmentId;
  name: string;
  path: string;
  size: number;
}

export interface DraftFilePorts {
  addFile(params: AttachmentAddFileParams): Promise<AttachmentAddFileResult>;
  addPart(params: AttachmentAddFilePartParams): Promise<FileUpload>;
  remove(attachment: AttachmentId): Promise<unknown>;
  /** A failure in words for the chip. */
  errorText(error: unknown): string;
}

/** Whether files may be attached now: yes, or no with the words that say why. */
export type FileAdmit = { ok: true } | { ok: false; reason: string };

interface DraftState {
  files: DraftFile[];
  /** The last refusal of a paste, drop or pick (too big, no workspace). */
  notice: string | null;
}

/** The name a file is announced under: its own, or "file" for a blob that has none. */
export function fileName(blob: Blob): string {
  return blob instanceof File && blob.name !== "" ? blob.name : "file";
}

/** How far its upload went, from 0 to 1; an empty file is whole. */
export function progressOf(file: Pick<DraftFile, "received" | "size">): number {
  return file.size <= 0 ? 1 : Math.min(1, Math.max(0, file.received / file.size));
}

/** The refusal of the files over the limit, or null when none is. */
export function tooBigNotice(blobs: readonly Blob[]): string | null {
  const big = blobs.filter((b) => b.size > FILE_LIMITS.bytes);
  const [first] = big;
  if (first === undefined) return null;
  return big.length === 1 ? fwt("tooBig", { name: fileName(first) }) : fwt("tooBigMany", { count: big.length });
}

/**
 * What of `blobs` a draft already holding `have` files takes: those within the size limit, up to the
 * room left under the count limit, in order; and the refusal of the rest, or null when none is.
 */
export function fitFiles(blobs: readonly Blob[], have: number): { taken: Blob[]; notice: string | null } {
  const fitting = blobs.filter((b) => b.size <= FILE_LIMITS.bytes);
  const taken = fitting.slice(0, Math.max(0, FILE_LIMITS.count - have));
  const notice = tooBigNotice(blobs) ?? (taken.length < fitting.length ? fwt("tooMany", { count: FILE_LIMITS.count }) : null);
  return { taken, notice };
}

export function createDraftFiles(ports: DraftFilePorts) {
  const [drafts, setDrafts] = createStore<Record<string, DraftState | undefined>>({});
  let next = 0;

  const filesOf = (conversation: string): readonly DraftFile[] => drafts[conversation]?.files ?? [];
  const has = (conversation: string, key: string) => filesOf(conversation).some((f) => f.key === key);
  const ensure = (conversation: string) => {
    if (!(conversation in drafts)) setDrafts(conversation, { files: [], notice: null });
  };
  const patch = (conversation: string, key: string, change: Partial<DraftFile>) => {
    setDrafts(conversation, "files", (f) => f.key === key, change);
  };
  const setNotice = (conversation: string, notice: string | null) => {
    ensure(conversation);
    setDrafts(conversation, "notice", notice);
  };
  const fail = (conversation: string, key: string, error: string) => {
    if (has(conversation, key)) patch(conversation, key, { state: "failed", error });
  };

  /**
   * Announces one reserved file, then sends its bytes part after part, each at the offset the
   * server answered last; an empty file is one empty part. A file removed meanwhile stops, and
   * `remove` lets it go on the server.
   */
  async function upload(conversation: string, key: string, blob: Blob): Promise<void> {
    let id: AttachmentId;
    try {
      const { attachment } = await ports.addFile({ conversation, name: fileName(blob), size: blob.size });
      if (!has(conversation, key)) {
        void ports.remove(attachment.id).catch(() => undefined);
        return;
      }
      id = attachment.id;
      patch(conversation, key, { attachment: id, name: attachment.name, path: attachment.path });
    } catch (error) {
      fail(conversation, key, ports.errorText(error));
      return;
    }
    let offset = 0;
    try {
      for (;;) {
        const part = new Uint8Array(await blob.slice(offset, offset + FILE_LIMITS.part).arrayBuffer());
        if (!has(conversation, key)) return;
        const answer = await ports.addPart({ attachment: id, offset, data: toBase64(part) });
        if (!has(conversation, key)) return;
        patch(conversation, key, { received: answer.received });
        if (answer.complete) {
          patch(conversation, key, { state: "ready" });
          return;
        }
        if (answer.received <= offset) {
          fail(conversation, key, fwt("stalled"));
          return;
        }
        offset = answer.received;
      }
    } catch (error) {
      fail(conversation, key, ports.errorText(error));
    }
  }

  /**
   * Attaches what a paste, drop or pick brought that is not an image. Refused whole when `admit`
   * says no; a file over the limit is refused before any upload, and said. The others upload one
   * after another. Resolves once every upload is settled.
   */
  async function attach(conversation: string, blobs: readonly Blob[], admit: FileAdmit): Promise<void> {
    if (blobs.length === 0) return;
    if (!admit.ok) {
      setNotice(conversation, admit.reason);
      return;
    }
    const fit = fitFiles(blobs, filesOf(conversation).filter((f) => f.state !== "failed").length);
    setNotice(conversation, fit.notice);
    const taken = fit.taken.map((blob) => ({ blob, key: `file-${++next}` }));
    setDrafts(conversation, "files", produce((list) => {
      for (const t of taken) {
        list.push({ key: t.key, state: "uploading", name: fileName(t.blob), size: t.blob.size, received: 0, attachment: null, path: null, error: null });
      }
    }));
    // One after another: a part is a few megabytes on the one socket every view shares.
    for (const t of taken) await upload(conversation, t.key, t.blob);
  }

  /** Puts files already on the server back into the draft, ready, in order (a queued message taken back). */
  function restore(conversation: string, files: readonly RestoredFile[]): void {
    if (files.length === 0) return;
    ensure(conversation);
    setDrafts(conversation, "files", produce((list) => {
      for (const f of files) {
        list.push({ key: `file-${++next}`, state: "ready", name: f.name, size: f.size, received: f.size, attachment: f.attachment, path: f.path, error: null });
      }
    }));
    // Taken back whole, never cut: over the limit, the notice says so and the person removes some.
    if (filesOf(conversation).filter((f) => f.state !== "failed").length > FILE_LIMITS.count) {
      setNotice(conversation, fwt("tooMany", { count: FILE_LIMITS.count }));
    }
  }

  /** The ✕: takes the file out of the draft, and off the server once it is there. */
  function remove(conversation: string, key: string): void {
    const file = filesOf(conversation).find((f) => f.key === key);
    if (!file) return;
    setDrafts(conversation, "files", (list) => list.filter((f) => f.key !== key));
    // Best effort: an unsent file the server keeps is dropped by it later.
    if (file.attachment) void ports.remove(file.attachment).catch(() => undefined);
  }

  return {
    filesOf,
    noticeOf: (conversation: string): string | null => drafts[conversation]?.notice ?? null,
    setNotice,
    attach,
    restore,
    remove,
    /** Whether a file is still uploading: Send waits for it. */
    uploading: (conversation: string) => filesOf(conversation).some((f) => f.state === "uploading"),
    /** The ready files, in order: what Send sends. */
    ready: (conversation: string) => filesOf(conversation).filter((f): f is DraftFile & { attachment: AttachmentId } => f.state === "ready" && f.attachment !== null),
    /** A deleted conversation's draft, once its undo window is over. */
    drop: (conversation: string) => {
      setDrafts(conversation, undefined);
    },
    /** After a send: the draft starts again empty. */
    clear: (conversation: string) => { setDrafts(conversation, { files: [], notice: null }); },
    /** After a send: the files it took leave the draft; one attached while it was being sent stays. */
    sent: (conversation: string, keys: ReadonlySet<string>) => {
      if (!(conversation in drafts)) return;
      setDrafts(conversation, { files: filesOf(conversation).filter((f) => !keys.has(f.key)), notice: null });
    },
  };
}

export type DraftFiles = ReturnType<typeof createDraftFiles>;
