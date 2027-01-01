// Images in the Files tab (views/filePane.ts, imagePreview.ts), run against a stand-in shell
// (fakeShell.ts): a raster image opens as `ui-image` fed by `file.image`, with its facts; one over
// the cap keeps the binary sentence and says why there is no preview; an SVG opens as code with a
// Code | Preview switch; a change on disk moves the image's `rev`; and no record or command ever
// names a node the shell no longer holds.

import { MAX_IMAGE_BYTES } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const PNG_SIZE = 176_128;
const SVG = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n";

/** What `file.info` answers per path; a test changes an entry to change the disk. */
let infos: Record<string, Record<string, unknown>>;
let versions: Record<string, string>;
let shell: FakeShell;

function freshDisk(): void {
  versions = { "img/a.png": "a1", "img/icon.svg": "b1" };
  infos = {
    "img/a.png": { path: "img/a.png", size: PNG_SIZE, binary: true, type: "PNG image", maxOpenMB: 8, image: true, mime: "image/png", version: "a1" },
    "img/big.jpg": { path: "img/big.jpg", size: MAX_IMAGE_BYTES + 1, binary: true, type: "JPEG image", maxOpenMB: 8, image: true, mime: "image/jpeg" },
    "img/data.bin": { path: "img/data.bin", size: 2048, binary: true, type: "binary .bin file", maxOpenMB: 8 },
    "img/icon.svg": { path: "img/icon.svg", size: SVG.length, binary: false, maxOpenMB: 8, image: true, mime: "image/svg+xml", version: "b1" },
    "notes.md": { path: "notes.md", size: 4, binary: false, maxOpenMB: 8, image: true, mime: "image/svg+xml", version: "c1" },
  };
}

async function start(): Promise<void> {
  freshDisk();
  shell = new FakeShell({
    "tree.list": ({ path }) =>
      path === "img"
        ? { path: "img", entries: ["a.png", "big.jpg", "data.bin", "icon.svg"].map((name) => ({ name, dir: false, size: 1 })) }
        : { path: "", entries: [{ name: "img", dir: true }, { name: "notes.md", dir: false, size: 4 }] },
    "file.info": ({ path }) => {
      const p = String(path);
      if (p === "img" || p === "") return { path: p, dir: true };
      return infos[p] ?? Promise.reject(new Error(`file not found: ${p}`));
    },
    "editor.version": ({ path }) => ({ version: versions[String(path)] ?? "x" }),
    "editor.open": ({ path }) => ({ version: versions[String(path)] ?? "x", size: SVG.length, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: SVG }),
    "editor.read": ({ version, from, to }) => ({ version, from, to, text: "" }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(path: string[], query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query } });
  await shell.settle();
}

const has = (tag: string) => shell.all(tag).length > 0;
const image = () => shell.find("ui-image");
const switcher = () => shell.find("ui-segmented");
const texts = () => shell.all("ui-text").map((n) => shell.text(n));
const facts = () => texts().find((t) => t.includes(" · ")) ?? null;

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
const closed = () => sent<{ name: string; node: string }>("command").filter((m) => m.name === "doc.close").map((m) => m.node);

async function on(name: string, payload: unknown): Promise<void> {
  shell.event(image(), name, payload);
  await shell.settle();
}

async function pick(mode: "text" | "rendered"): Promise<void> {
  shell.event(switcher(), "change", { value: mode });
  await shell.settle();
}

async function refresh(): Promise<void> {
  shell.event(shell.find("ui-page-toolbar", (n) => n.props.label === s.t("fileActions")), "press", { key: "refresh" });
  await shell.settle();
}

beforeEach(start);

afterEach(async () => {
  try {
    expect(sent("error")).toEqual([]);
    expect(shell.refused).toEqual([]);
    const live = new Set([...shell.walk()].map((n) => n.id));
    const late = sent<{ node: string; name: string }>("command").filter((c) => c.name !== "doc.close" && !live.has(c.node) && !closed().includes(c.node));
    expect(late).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("a raster image in the Files tab", () => {
  it("opens as ui-image fed by file.image, with its facts and no editor, switch or Save", async () => {
    await open(["img", "a.png"]);
    expect(image().props).toEqual({ label: "a.png", source: "file.image", args: { path: "img/a.png" }, rev: "a1", backdrop: "checker", zoom: true, keep: "image:img/a.png" });
    const save = shell.all("ui-button").some((n) => shell.text(n) === s.t("save"));
    expect([has("ui-code-editor"), has("ui-segmented"), save]).toEqual([false, false, false]);
    expect(facts()).toBe(s.t("imageFacts", { type: "PNG image", size: s.size(PNG_SIZE) }));
    // The bytes never pass through the view: it never calls file.image itself.
    expect(shell.calls.map((c) => c.handler)).not.toContain("file.image");
  });

  it("adds the pixels from load, and says a failure until the next image comes", async () => {
    await open(["img", "a.png"]);
    await on("load", { width: 1440, height: 900 });
    expect(facts()).toBe(`PNG image · 1,440 × 900 · ${s.size(PNG_SIZE)}`);
    await on("error", { code: "decode", message: "The image could not be decoded." });
    expect(texts()).toContain(s.t("imageFailed"));
    // The shell's image already says it could not be shown and why: this line says what to do, not the same again, nor a retry that cannot help.
    expect(s.t("imageFailed")).not.toMatch(/could not be shown|retry/);
    expect(s.t("imageFailed")).toContain("replace it");
    expect(facts()).toBe(s.t("imageFacts", { type: "PNG image", size: s.size(PNG_SIZE) }));
    await on("load", { width: 10, height: 20 });
    expect(texts()).not.toContain(s.t("imageFailed"));
  });

  it.each([null, "x", { width: "1440", height: 900 }, { width: -1, height: 2 }, { width: 1.5, height: 2 }, { width: 2e9, height: 2 }])(
    "ignores the load payload %j for its pixels",
    async (payload) => {
      await open(["img", "a.png"]);
      await on("load", payload);
      expect(facts()).toBe(s.t("imageFacts", { type: "PNG image", size: s.size(PNG_SIZE) }));
    },
  );

  it("follows a change on disk: the same node, a new rev and size", async () => {
    await open(["img", "a.png"]);
    const node = image().id;
    versions["img/a.png"] = "a2";
    infos["img/a.png"] = { ...infos["img/a.png"], size: 2048, version: "a2" };
    await refresh();
    expect([image().id, image().props.rev]).toEqual([node, "a2"]);
    expect(facts()).toBe(s.t("imageFacts", { type: "PNG image", size: s.size(2048) }));
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toEqual([s.t("fileReloaded", { name: "a.png" })]);
  });

  it("says when the file is the same as on disk, and fetches nothing new", async () => {
    await open(["img", "a.png"]);
    await refresh();
    expect(image().props.rev).toBe("a1");
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toEqual([s.t("fileUpToDate", { name: "a.png" })]);
  });

  it("opens again as binary when the image on disk grew past the cap", async () => {
    await open(["img", "a.png"]);
    versions["img/a.png"] = "a3";
    infos["img/a.png"] = { ...infos["img/a.png"], size: MAX_IMAGE_BYTES + 10, version: undefined };
    await refresh();
    expect(has("ui-image")).toBe(false);
    expect(texts()).toContain(s.t("imageTooLarge", { limit: s.size(MAX_IMAGE_BYTES) }));
  });

  it("keeps the image node across a relabel", async () => {
    await open(["img", "a.png"]);
    const node = image().id;
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: {}, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular" });
    await shell.settle();
    expect(image().id).toBe(node);
  });
});

describe("a file that is not previewed", () => {
  it("over the cap: the binary sentence, and why there is no preview", async () => {
    await open(["img", "big.jpg"]);
    expect(has("ui-image")).toBe(false);
    expect(texts()).toEqual(expect.arrayContaining([
      s.t("binary", { type: "JPEG image", size: s.size(MAX_IMAGE_BYTES + 1) }),
      s.t("imageTooLarge", { limit: s.size(MAX_IMAGE_BYTES) }),
    ]));
  });

  it("another binary file: today's sentence alone", async () => {
    await open(["img", "data.bin"]);
    expect(has("ui-image")).toBe(false);
    expect(texts()).toContain(s.t("binary", { type: "binary .bin file", size: s.size(2048) }));
    expect(texts()).not.toContain(s.t("imageTooLarge", { limit: s.size(MAX_IMAGE_BYTES) }));
  });

  it("a Markdown file stays Markdown whatever its first bytes", async () => {
    await open(["notes.md"]);
    expect(switcher().props.label).toBe(s.t("modeLabel"));
    expect(has("ui-image")).toBe(false);
  });
});

describe("an SVG file", () => {
  it("opens as its code, with a Code | Preview switch", async () => {
    await open(["img", "icon.svg"]);
    expect(shell.find("ui-code-editor").props.doc).toBe("img/icon.svg");
    expect(switcher().props).toMatchObject({ value: "text", label: s.t("svgModeLabel") });
    expect((switcher().props.options as { label: string }[]).map((o) => o.label)).toEqual([s.t("modeCode"), s.t("modePreview")]);
    expect(has("ui-image")).toBe(false);
  });

  it("previews as ui-image, closing the clean document, and goes back to its code", async () => {
    await open(["img", "icon.svg"]);
    const editor = shell.find("ui-code-editor").id;
    const sw = switcher().id;
    await pick("rendered");
    expect(image().props).toEqual({ label: "icon.svg", source: "file.image", args: { path: "img/icon.svg" }, rev: "b1", backdrop: "checker", zoom: true, keep: "image:img/icon.svg" });
    expect([has("ui-code-editor"), switcher().id, switcher().props.value, closed()]).toEqual([false, sw, "rendered", [editor]]);
    expect(facts()).toBe(s.t("imageFacts", { type: "SVG image", size: s.size(SVG.length) }));
    await pick("text");
    expect([has("ui-image"), shell.find("ui-code-editor").props.doc]).toEqual([false, "img/icon.svg"]);
  });

  it("says unsaved edits are not in the preview", async () => {
    await open(["img", "icon.svg"]);
    shell.event(shell.find("ui-code-editor"), "dirty", { dirty: true, rev: 1 });
    await shell.settle();
    await pick("rendered");
    expect(closed()).toEqual([]);
    expect(texts()).toContain(s.t("previewUnsaved"));
  });

  it("takes the address's view, and remembers its mode for the session", async () => {
    await open(["img", "icon.svg"], { view: "rendered" });
    expect(has("ui-image")).toBe(true);
    await open(["img", "a.png"]);
    await open(["img", "icon.svg"]);
    expect([has("ui-image"), switcher().props.value]).toEqual([true, "rendered"]);
  });

  it("loses its switch when it is no longer an SVG on disk", async () => {
    await open(["img", "icon.svg"]);
    versions["img/icon.svg"] = "b2";
    infos["img/icon.svg"] = { path: "img/icon.svg", size: 5, binary: false, maxOpenMB: 8 };
    // The editor knows its version once ready; the next look finds another.
    shell.event(shell.find("ui-code-editor"), "ready", { version: "b1", size: SVG.length, lines: 2, mode: "buffer", readOnly: false });
    await shell.settle();
    await refresh();
    expect([has("ui-segmented"), has("ui-code-editor")]).toEqual([false, true]);
  });
});
