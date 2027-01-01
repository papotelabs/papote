// PDFs in the Files tab (views/filePane.ts, pdfPreview.ts, panePreview.ts), run against a stand-in
// shell (fakeShell.ts): a PDF opens as `ui-pdf` fed by `file.pdf`, with its facts and no editor,
// switch or Save; the pages come from `load`, a warning line from `error`; a change on disk moves
// its `rev`; one over the cap keeps the binary sentence and says why; and no record or command
// ever names a node the shell no longer holds.

import { MAX_PDF_BYTES } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { iconOf } from "../views/address.ts";
import { codeOf, pagesOf, pdfFacts, pdfProblem } from "../views/pdfPreview.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const PDF_SIZE = 1_468_006;

/** What `file.info` answers per path; a test changes an entry to change the disk. */
let infos: Record<string, Record<string, unknown>>;
let versions: Record<string, string>;
let shell: FakeShell;

function freshDisk(): void {
  versions = { "docs/a.pdf": "d1" };
  infos = {
    "docs/a.pdf": { path: "docs/a.pdf", size: PDF_SIZE, binary: true, type: "PDF document", maxOpenMB: 8, pdf: true, version: "d1" },
    "docs/big.pdf": { path: "docs/big.pdf", size: MAX_PDF_BYTES + 1, binary: true, type: "PDF document", maxOpenMB: 8, pdf: true },
    "docs/text.pdf": { path: "docs/text.pdf", size: MAX_PDF_BYTES + 1, binary: false, maxOpenMB: 100, pdf: true },
  };
}

async function start(): Promise<void> {
  freshDisk();
  shell = new FakeShell({
    "tree.list": ({ path }) =>
      path === "docs"
        ? { path: "docs", entries: ["a.pdf", "big.pdf", "text.pdf"].map((name) => ({ name, dir: false, size: 1 })) }
        : { path: "", entries: [{ name: "docs", dir: true }] },
    "file.info": ({ path }) => {
      const p = String(path);
      if (p === "docs" || p === "") return { path: p, dir: true };
      return infos[p] ?? Promise.reject(new Error(`file not found: ${p}`));
    },
    "editor.version": ({ path }) => ({ version: versions[String(path)] ?? "x" }),
    "editor.open": () => ({ version: "t1", size: 2, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "x\n" }),
    "editor.read": ({ version, from, to }) => ({ version, from, to, text: "" }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(path: string[]): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query: {} } });
  await shell.settle();
}

const has = (tag: string) => shell.all(tag).length > 0;
const pdf = () => shell.find("ui-pdf");
const texts = () => shell.all("ui-text").map((n) => shell.text(n));
const facts = () => texts().find((t) => t.startsWith(s.t("pdfDocument"))) ?? null;
const plain = s.t("pdfFacts", { type: "PDF document", size: s.size(PDF_SIZE) });

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}

async function on(name: string, payload: unknown): Promise<void> {
  shell.event(pdf(), name, payload);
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
    const late = sent<{ node: string; name: string }>("command").filter((c) => !live.has(c.node));
    expect(late).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("a PDF in the Files tab", () => {
  it("opens as ui-pdf fed by file.pdf, with its facts and no editor, switch or Save", async () => {
    await open(["docs", "a.pdf"]);
    expect(pdf().props).toEqual({ label: "a.pdf", source: "file.pdf", args: { path: "docs/a.pdf" }, rev: "d1", keep: "pdf:docs/a.pdf" });
    const save = shell.all("ui-button").some((n) => shell.text(n) === s.t("save"));
    expect([has("ui-code-editor"), has("ui-segmented"), save]).toEqual([false, false, false]);
    expect(facts()).toBe(plain);
    // The bytes never pass through the view: it never calls file.pdf itself.
    expect(shell.calls.map((c) => c.handler)).not.toContain("file.pdf");
  });

  it("adds the pages from load, and says a failure until the next document comes", async () => {
    await open(["docs", "a.pdf"]);
    await on("load", { pages: 12 });
    expect(facts()).toBe(`PDF document · 12 pages · ${s.size(PDF_SIZE)}`);
    await on("error", { code: "decode", message: "pdf.js could not read it." });
    expect(texts()).toContain(s.t("pdfFailed"));
    // The shell's document already says it could not be shown and why: this line says what to do.
    expect(s.t("pdfFailed")).not.toMatch(/could not be shown|retry/);
    expect(s.t("pdfFailed")).toContain("replace it");
    expect(facts()).toBe(plain);
    await on("load", { pages: 1 });
    expect(facts()).toBe(`PDF document · 1 page · ${s.size(PDF_SIZE)}`);
    expect(texts()).not.toContain(s.t("pdfFailed"));
  });

  it("says why for a password or a document too large", async () => {
    await open(["docs", "a.pdf"]);
    await on("error", { code: "password", message: "encrypted" });
    expect(texts()).toContain(s.t("pdfPassword"));
    await on("error", { code: "too-large", message: "The document is over 64 MB." });
    expect(texts()).toContain(s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) }));
  });

  it.each([null, "x", { pages: "12" }, { pages: 0 }, { pages: 1.5 }, { pages: 2e9 }])("ignores the load payload %j for its pages", async (payload) => {
    await open(["docs", "a.pdf"]);
    await on("load", payload);
    expect(facts()).toBe(plain);
  });

  it("follows a change on disk: the same node, a new rev and size", async () => {
    await open(["docs", "a.pdf"]);
    const node = pdf().id;
    versions["docs/a.pdf"] = "d2";
    infos["docs/a.pdf"] = { ...infos["docs/a.pdf"], size: 2048, version: "d2" };
    await refresh();
    expect([pdf().id, pdf().props.rev]).toEqual([node, "d2"]);
    expect(facts()).toBe(s.t("pdfFacts", { type: "PDF document", size: s.size(2048) }));
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toEqual([s.t("fileReloaded", { name: "a.pdf" })]);
  });

  it("says when the file is the same as on disk, and reads nothing new", async () => {
    await open(["docs", "a.pdf"]);
    await on("load", { pages: 2 });
    const node = pdf().id;
    await refresh();
    expect([pdf().id, pdf().props.rev]).toEqual([node, "d1"]);
    expect(sent<{ text: string }>("toast").map((t) => t.text)).toEqual([s.t("fileUpToDate", { name: "a.pdf" })]);
  });

  it("asks again on Refresh for a change whose file.info failed", async () => {
    await open(["docs", "a.pdf"]);
    const info = infos["docs/a.pdf"];
    versions["docs/a.pdf"] = "d2";
    delete infos["docs/a.pdf"]; // file.info fails for the change seen
    await refresh();
    expect(pdf().props.rev).toBe("d1");
    infos["docs/a.pdf"] = { ...info, size: 2048, version: "d2" };
    await refresh(); // the version known is d2 already: only the missed update brings it
    expect(pdf().props.rev).toBe("d2");
    expect(facts()).toBe(s.t("pdfFacts", { type: "PDF document", size: s.size(2048) }));
  });

  it("reads a document that could not be shown again on Refresh, the same version", async () => {
    await open(["docs", "a.pdf"]);
    await on("error", { code: "network", message: "file.pdf failed" });
    const node = pdf().id;
    await refresh();
    expect(pdf().id).not.toBe(node);
    expect(pdf().props.rev).toBe("d1");
    expect(texts()).not.toContain(s.t("pdfFailed"));
    // Shown again, it is healthy: the next Refresh only compares the version.
    await on("load", { pages: 1 });
    const again = pdf().id;
    await refresh();
    expect(pdf().id).toBe(again);
  });

  it("opens again as what it is when it is no longer a PDF on disk", async () => {
    await open(["docs", "a.pdf"]);
    versions["docs/a.pdf"] = "d3";
    infos["docs/a.pdf"] = { path: "docs/a.pdf", size: 2, binary: false, maxOpenMB: 8 };
    await refresh();
    expect([has("ui-pdf"), has("ui-code-editor")]).toEqual([false, true]);
  });

  it("opens again as binary when it grew past the cap", async () => {
    await open(["docs", "a.pdf"]);
    versions["docs/a.pdf"] = "d4";
    infos["docs/a.pdf"] = { ...infos["docs/a.pdf"], size: MAX_PDF_BYTES + 10, version: undefined };
    await refresh();
    expect(has("ui-pdf")).toBe(false);
    expect(texts()).toContain(s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) }));
  });

  it("keeps the document node across a relabel, its facts redrawn", async () => {
    await open(["docs", "a.pdf"]);
    await on("load", { pages: 3 });
    const node = pdf().id;
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: {}, theme: { mode: "light", tokens: {} }, locale: "fr", size: "regular" });
    await shell.settle();
    expect(pdf().id).toBe(node);
    expect(facts()).toBe(pdfFacts(strings("fr"), PDF_SIZE, 3));
  });
});

describe("a PDF that is not shown", () => {
  it("over the cap: the binary sentence, and why it is not shown", async () => {
    await open(["docs", "big.pdf"]);
    expect(has("ui-pdf")).toBe(false);
    expect(texts()).toEqual(expect.arrayContaining([
      s.t("binary", { type: "PDF document", size: s.size(MAX_PDF_BYTES + 1) }),
      s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) }),
    ]));
  });

  it("over the cap without a NUL byte: still not opened in the editor", async () => {
    await open(["docs", "text.pdf"]);
    expect([has("ui-pdf"), has("ui-code-editor")]).toEqual([false, false]);
    expect(texts()).toContain(s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) }));
  });
});

describe("the PDF's words", () => {
  it("count the pages in the locale", () => {
    expect(pdfFacts(s, 1024, null)).toBe(`PDF document · ${s.size(1024)}`);
    expect(pdfFacts(s, 1024, 1200)).toBe(`PDF document · 1,200 pages · ${s.size(1024)}`);
  });

  it("read only a load's whole pages and an error's code", () => {
    expect([pagesOf({ pages: 7 }), pagesOf({}), pagesOf(undefined)]).toEqual([7, null, null]);
    expect([codeOf({ code: "password" }), codeOf({ code: 3 }), codeOf(null)]).toEqual(["password", "", ""]);
    expect(pdfProblem(s, "")).toBe(s.t("pdfFailed"));
  });

  it("give a PDF the file-text icon, whatever the case of its name", () => {
    expect([iconOf("a/b.PDF", false), iconOf("doc.pdf", false), iconOf("x.pdf", true), iconOf("a.png", false)]).toEqual(["file-text", "file-text", "folder", "image"]);
  });
});
