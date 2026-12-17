import { describe, expect, it } from "vitest";
import { pastedAttachments, sortAttachments, type PasteLike } from "../src/state/attachSort";

const PNG_HEAD = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

function png(name = "shot.png", type = "image/png"): File {
  const b = new Uint8Array(32);
  b.set(PNG_HEAD);
  return new File([b], name, { type });
}

const text = (name: string, type = "text/plain") => new File(["hello"], name, { type });

function clipboard(options: { text?: string; files?: File[]; items?: { kind: string; file: File | null }[] }): PasteLike {
  return {
    getData: (type) => (type === "text/plain" ? options.text ?? "" : ""),
    files: options.files ?? [],
    items: (options.items ?? []).map((i) => ({ kind: i.kind, getAsFile: () => i.file })),
  };
}

describe("pastedAttachments", () => {
  it("takes every file copied in the file manager, images and others", () => {
    const pdf = new File(["%PDF"], "report.pdf", { type: "application/pdf" });
    const shot = png();
    const noType = text("Makefile", "");
    expect(pastedAttachments(clipboard({ files: [pdf, shot, noType] }))).toEqual([pdf, shot, noType]);
  });

  it("reads the items of kind file when the files list is empty", () => {
    const zip = new File(["PK"], "a.zip", { type: "application/zip" });
    const pasted = pastedAttachments(clipboard({ items: [{ kind: "string", file: null }, { kind: "file", file: zip }, { kind: "file", file: null }] }));
    expect(pasted).toEqual([zip]);
  });

  it("lets text win over images, as before, but still takes the other files", () => {
    const csv = text("data.csv", "text/csv");
    expect(pastedAttachments(clipboard({ text: "a cell", files: [png()] }))).toEqual([]);
    expect(pastedAttachments(clipboard({ text: "names", files: [png(), csv] }))).toEqual([csv]);
  });

  it("takes nothing from a paste of text alone", () => {
    expect(pastedAttachments(clipboard({ text: "just words" }))).toEqual([]);
  });
});

describe("sortAttachments", () => {
  it("sorts by the first bytes, never by the name or declared type, keeping the order", async () => {
    const real = png("a.png");
    const misnamed = png("picture.txt", "text/plain");
    const fake = text("fake.png", "image/png");
    const svg = new File(["<svg/>"], "logo.svg", { type: "image/svg+xml" });
    const notes = text("notes.md");
    const sorted = await sortAttachments([real, fake, notes, misnamed, svg]);
    expect(sorted.images).toEqual([real, misnamed]);
    expect(sorted.files).toEqual([fake, notes, svg]);
  });

  it("sends a blob that cannot be read to the files, where its chip says why", async () => {
    const broken = new File(["x"], "gone.bin");
    Object.defineProperty(broken, "slice", { value: () => ({ arrayBuffer: () => Promise.reject(new Error("NotFoundError")) }) });
    const sorted = await sortAttachments([broken]);
    expect(sorted).toEqual({ images: [], files: [broken] });
  });
});
