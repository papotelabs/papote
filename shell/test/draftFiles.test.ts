import type { AttachmentAddFileParams } from "@bindings/AttachmentAddFileParams";
import type { AttachmentAddFilePartParams } from "@bindings/AttachmentAddFilePartParams";
import type { FileUpload } from "@bindings/FileUpload";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { FILE_LIMITS, createDraftFiles, progressOf, type DraftFilePorts } from "../src/state/draftFiles";
import { fwt } from "../src/state/fileStrings";

const MIB = 1024 * 1024;

function file(size: number, name = "report.pdf"): File {
  return new File([new Uint8Array(size)], name, { type: "application/pdf" });
}

/** A file that says it is `size` bytes without holding them: for the limit, never read. */
function huge(size: number, name = "disk.iso"): File {
  const f = new File([], name);
  Object.defineProperty(f, "size", { value: size });
  return f;
}

/** A promise released by hand. */
function deferred() {
  let release: () => void = () => undefined;
  const promise = new Promise<undefined>((r) => { release = () => { r(undefined); }; });
  return { promise, resolve: () => { release(); } };
}

interface Options {
  /** How many bytes of each part the server keeps (all when absent). */
  keep?: (part: AttachmentAddFilePartParams, bytes: number) => number;
  failAdd?: unknown;
  failPart?: (part: AttachmentAddFilePartParams) => Error | null;
  /** Holds each part's answer until released. */
  hold?: () => Promise<unknown>;
}

function harness(options: Options = {}) {
  const added: AttachmentAddFileParams[] = [];
  const parts: { attachment: string; offset: number; bytes: number }[] = [];
  const removed: string[] = [];
  const sizes = new Map<string, { size: number; received: number }>();
  let n = 0;
  const ports: DraftFilePorts = {
    addFile(params) {
      added.push(params);
      if (options.failAdd !== undefined) return Promise.reject(options.failAdd instanceof Error ? options.failAdd : new Error("refused"));
      const id = `a_${String(++n)}`;
      sizes.set(id, { size: params.size, received: 0 });
      // The server keeps a safe, unique name: shown as it answers.
      const name = `kept-${params.name}`;
      return Promise.resolve({ attachment: { id, name, size: params.size, path: `.papote/attachments/c1/${name}` } });
    },
    async addPart(params) {
      const bytes = atob(params.data).length;
      parts.push({ attachment: params.attachment, offset: params.offset, bytes });
      if (options.hold) await options.hold();
      const refusal = options.failPart?.(params);
      if (refusal) throw refusal;
      const s = sizes.get(params.attachment);
      if (!s) throw new Error("unknown");
      if (params.offset !== s.received) throw new Error(`offset ${String(params.offset)} is not ${String(s.received)}`);
      s.received += options.keep ? options.keep(params, bytes) : bytes;
      const answer: FileUpload = { received: s.received, complete: s.received === s.size };
      return answer;
    },
    remove(id) {
      removed.push(id);
      return Promise.resolve({});
    },
    errorText: (e) => (e instanceof Error ? e.message : "?"),
  };
  return { draft: createDraftFiles(ports), added, parts, removed };
}

const OK = { ok: true } as const;

describe("uploading a file in parts", () => {
  it("announces it, sends 4 MiB parts at the offsets reached, and makes it ready under the server's name", async () => {
    const { draft, added, parts } = harness();
    await draft.attach("c1", [file(9 * MIB)], OK);
    expect(added).toEqual([{ conversation: "c1", name: "report.pdf", size: 9 * MIB }]);
    expect(parts).toEqual([
      { attachment: "a_1", offset: 0, bytes: FILE_LIMITS.part },
      { attachment: "a_1", offset: 4 * MIB, bytes: FILE_LIMITS.part },
      { attachment: "a_1", offset: 8 * MIB, bytes: MIB },
    ]);
    const [f] = draft.filesOf("c1");
    expect(f).toMatchObject({ state: "ready", name: "kept-report.pdf", path: ".papote/attachments/c1/kept-report.pdf", attachment: "a_1", received: 9 * MIB });
    expect(draft.ready("c1").map((r) => r.attachment)).toEqual(["a_1"]);
    expect(draft.uploading("c1")).toBe(false);
  });

  it("starts the next part where the server's received count stands", async () => {
    // The server keeps only the first MiB of the first part.
    const { draft, parts } = harness({ keep: (p, bytes) => (p.offset === 0 ? MIB : bytes) });
    await draft.attach("c1", [file(6 * MIB)], OK);
    expect(parts.map((p) => [p.offset, p.bytes])).toEqual([[0, 4 * MIB], [MIB, 4 * MIB], [5 * MIB, MIB]]);
    expect(draft.filesOf("c1")[0]?.state).toBe("ready");
  });

  it("sends an empty file as one empty part", async () => {
    const { draft, parts } = harness();
    await draft.attach("c1", [file(0, "empty.txt")], OK);
    expect(parts).toEqual([{ attachment: "a_1", offset: 0, bytes: 0 }]);
    expect(draft.filesOf("c1")[0]?.state).toBe("ready");
  });

  it("fails a file whose upload stops advancing, rather than loop", async () => {
    const { draft, parts } = harness({ keep: () => 0 });
    await draft.attach("c1", [file(10)], OK);
    expect(parts).toHaveLength(1);
    expect(draft.filesOf("c1")[0]).toMatchObject({ state: "failed", error: fwt("stalled") });
  });

  it("shows how far it went, and Send waits until it is complete", async () => {
    let gate = deferred();
    const { draft, parts } = harness({ hold: () => gate.promise });
    const done = draft.attach("c1", [file(6 * MIB)], OK);
    expect(draft.uploading("c1")).toBe(true);
    expect(draft.ready("c1")).toEqual([]);
    await vi.waitFor(() => { expect(parts).toHaveLength(1); });
    const first = gate;
    gate = deferred();
    first.resolve();
    await vi.waitFor(() => { expect(parts).toHaveLength(2); });
    const f = draft.filesOf("c1")[0];
    expect(f?.received).toBe(4 * MIB);
    expect(f && progressOf(f)).toBeCloseTo(4 / 6);
    expect(draft.uploading("c1")).toBe(true);
    gate.resolve();
    await done;
    expect(draft.uploading("c1")).toBe(false);
    expect(draft.ready("c1")).toHaveLength(1);
  });
});

describe("the limit and refusals", () => {
  it("refuses a file over 50 MB before any upload, and uploads the others", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [huge(FILE_LIMITS.bytes + 1), file(10, "small.txt")], OK);
    expect(added.map((a) => a.name)).toEqual(["small.txt"]);
    expect(draft.filesOf("c1").map((f) => f.name)).toEqual(["kept-small.txt"]);
    expect(draft.noticeOf("c1")).toBe(fwt("tooBig", { name: "disk.iso" }));
  });

  it("takes a file of exactly 50 MB", async () => {
    const { draft, added } = harness({ failPart: () => new Error("stop here") });
    await draft.attach("c1", [huge(FILE_LIMITS.bytes)], OK);
    expect(added).toHaveLength(1);
    expect(draft.noticeOf("c1")).toBeNull();
  });

  it("refuses them all when files may not be attached, and says why", async () => {
    const { draft, added } = harness();
    await draft.attach("c1", [file(10)], { ok: false, reason: "no folder here" });
    expect(added).toEqual([]);
    expect(draft.filesOf("c1")).toEqual([]);
    expect(draft.noticeOf("c1")).toBe("no folder here");
  });

  it("shows a refused announcement on its chip, in the server's words", async () => {
    const { draft } = harness({ failAdd: new RpcFailure({ code: codes.invalidParams, message: "invalid: no folder" }) });
    await draft.attach("c1", [file(10)], OK);
    expect(draft.filesOf("c1")[0]).toMatchObject({ state: "failed", attachment: null });
    expect(draft.ready("c1")).toEqual([]);
    expect(draft.uploading("c1")).toBe(false);
  });

  it("shows a refused part on its chip, and sends no more parts", async () => {
    const { draft, parts } = harness({ failPart: (p) => (p.offset > 0 ? new Error("the part ends past the file's size") : null) });
    await draft.attach("c1", [file(5 * MIB)], OK);
    expect(parts).toHaveLength(2);
    expect(draft.filesOf("c1")[0]).toMatchObject({ state: "failed", error: "the part ends past the file's size" });
  });
});

describe("removing and sending", () => {
  it("takes a ready file off the draft and off the server", async () => {
    const { draft, removed } = harness();
    await draft.attach("c1", [file(10)], OK);
    const key = draft.filesOf("c1")[0]?.key ?? "";
    draft.remove("c1", key);
    expect(draft.filesOf("c1")).toEqual([]);
    expect(removed).toEqual(["a_1"]);
  });

  it("stops an upload removed half way, and lets it go on the server", async () => {
    let gate = deferred();
    const { draft, parts, removed } = harness({ hold: () => gate.promise });
    const done = draft.attach("c1", [file(9 * MIB)], OK);
    await vi.waitFor(() => { expect(parts).toHaveLength(1); });
    draft.remove("c1", draft.filesOf("c1")[0]?.key ?? "");
    const held = gate;
    gate = deferred();
    held.resolve();
    gate.resolve();
    await done;
    expect(parts).toHaveLength(1);
    expect(removed).toEqual(["a_1"]);
    expect(draft.filesOf("c1")).toEqual([]);
  });

  it("lets go on the server a file removed before its announcement was answered", async () => {
    const { draft, removed, parts } = harness();
    const done = draft.attach("c1", [file(10)], OK);
    draft.remove("c1", draft.filesOf("c1")[0]?.key ?? "");
    await done;
    expect(removed).toEqual(["a_1"]);
    expect(parts).toEqual([]);
  });

  it("keeps after a send only what the send did not take", async () => {
    const { draft } = harness();
    await draft.attach("c1", [file(10, "a.txt"), file(10, "b.txt")], OK);
    const [a] = draft.ready("c1");
    draft.sent("c1", new Set([a?.key ?? ""]));
    expect(draft.filesOf("c1").map((f) => f.name)).toEqual(["kept-b.txt"]);
  });

  it("brings back a queued message's files, ready to send again", () => {
    const { draft } = harness();
    draft.restore("c1", [{ attachment: "a_9", name: "notes.txt", path: ".papote/attachments/c1/notes.txt", size: 3 }]);
    expect(draft.ready("c1").map((f) => [f.attachment, f.name])).toEqual([["a_9", "notes.txt"]]);
  });

  it("takes at most the room left under the message's file limit, across picks, and says so", async () => {
    const { draft, added } = harness();
    const many = (n: number) => Array.from({ length: n }, (_, i) => file(1, `f${String(i)}.txt`));
    await draft.attach("c1", many(15), OK);
    expect(draft.noticeOf("c1")).toBeNull();
    await draft.attach("c1", many(10), OK);
    expect(added).toHaveLength(FILE_LIMITS.count);
    expect(draft.filesOf("c1")).toHaveLength(FILE_LIMITS.count);
    expect(draft.noticeOf("c1")).toBe(fwt("tooMany", { count: FILE_LIMITS.count }));
  });

  it("does not count a failed file against the limit", async () => {
    const { draft } = harness({ failPart: (p) => (p.attachment === "a_1" ? new Error("down") : null) });
    await draft.attach("c1", [file(1, "bad.txt")], OK);
    await draft.attach("c1", Array.from({ length: FILE_LIMITS.count }, (_, i) => file(1, `g${String(i)}.txt`)), OK);
    expect(draft.ready("c1")).toHaveLength(FILE_LIMITS.count);
    expect(draft.noticeOf("c1")).toBeNull();
  });

  it("keeps every restored file when they pass the limit, and says so", () => {
    const { draft } = harness();
    const back = Array.from({ length: FILE_LIMITS.count + 1 }, (_, i) => ({ attachment: `a_${String(i)}`, name: `r${String(i)}.txt`, path: `p/r${String(i)}.txt`, size: 1 }));
    draft.restore("c1", back);
    expect(draft.filesOf("c1")).toHaveLength(FILE_LIMITS.count + 1);
    expect(draft.noticeOf("c1")).toBe(fwt("tooMany", { count: FILE_LIMITS.count }));
  });
});
