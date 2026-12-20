// @vitest-environment jsdom
// A view's `ui-pdf` (RemotePdf.tsx, PdfPages.tsx): the shell reads the document itself in slices
// through the view's own plugin's handler, again when `rev` changes, keeping the old document until
// the new one is open; draws only the pages near the viewport, at the pane's width, again when it
// settles; tells the view `load` with the page count and `error` with a code. pdf.js is faked here
// (pdfEngine.ts); test/scripts/pdfjsFrozenPrototype.test.ts runs the real one.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { HANDLER_ERROR } from "../src/plugins/runtimeErrors";
// As written: `?raw` skips the breakpoints' expansion (vite.config.ts).
import tailwindCss from "../src/styles/tailwind.css?raw";
import type { PdfDocument, PdfOpen, PdfRender } from "../src/ui/plugins/pdfEngine";
import { FakeWorker } from "./fakes";

let worker = new FakeWorker();
type Answer = (handler: string, args: Record<string, unknown>) => Promise<unknown>;
let answer: Answer = () => Promise.resolve(null);
const call = vi.fn<Answer>((handler, args) => answer(handler, args));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: (handler, args) => call(handler, args),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

/** A document pdf.js would open: `pages` pages, every render drawn at once unless held. */
interface FakeDoc extends PdfDocument {
  render: ReturnType<typeof vi.fn<PdfDocument["render"]>>;
  destroy: ReturnType<typeof vi.fn<() => void>>;
  cancels: number;
}
function fakeDoc(pages: number): FakeDoc {
  const doc: FakeDoc = {
    pages,
    first: { width: 600, height: 800 },
    cancels: 0,
    render: vi.fn((n: number): PdfRender => ({
      done: Promise.resolve({ canvas: Object.assign(document.createElement("canvas"), { title: `p${n}` }), size: { width: 600, height: n === 2 ? 400 : 800 } }),
      cancel: () => { doc.cancels++; },
    })),
    destroy: vi.fn(),
  };
  return doc;
}
let opening: (bytes: Uint8Array) => Promise<PdfOpen> = () => Promise.resolve({ ok: true, doc: fakeDoc(3) });
const openPdf = vi.fn((bytes: Uint8Array) => opening(bytes));
vi.mock("../src/ui/plugins/pdfEngine", () => ({ openPdf: (bytes: Uint8Array) => openPdf(bytes) }));

/** The observers the pages use: the test says which pages are near and how wide the pane is. */
let nearCallbacks: { cb: IntersectionObserverCallback; els: Set<Element> }[] = [];
let resizeCallbacks: { cb: ResizeObserverCallback; els: Element[] }[] = [];
beforeAll(() => {
  vi.stubGlobal("IntersectionObserver", class {
    private readonly entry: { cb: IntersectionObserverCallback; els: Set<Element> };
    constructor(cb: IntersectionObserverCallback) { this.entry = { cb, els: new Set() }; nearCallbacks.push(this.entry); }
    observe(el: Element): void { this.entry.els.add(el); }
    unobserve(el: Element): void { this.entry.els.delete(el); }
    disconnect(): void { this.entry.els.clear(); }
  });
  vi.stubGlobal("ResizeObserver", class {
    private readonly entry: { cb: ResizeObserverCallback; els: Element[] };
    constructor(cb: ResizeObserverCallback) { this.entry = { cb, els: [] }; resizeCallbacks.push(this.entry); }
    observe(el: Element): void { this.entry.els.push(el); }
    unobserve(): void { /* none */ }
    disconnect(): void { /* none */ }
  });
});

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

let dispose: (() => void) | undefined;
let host: HTMLElement;
const FILE_BYTES = [37, 80, 68, 70, 45, 49, 46, 52, 10, 1, 2, 3];
const b64 = (bytes: number[]) => btoa(String.fromCharCode(...bytes));
beforeEach(() => {
  worker = new FakeWorker();
  call.mockClear();
  openPdf.mockClear();
  nearCallbacks = [];
  resizeCallbacks = [];
  answer = (_h, args) => {
    const offset = Number(args.offset);
    return Promise.resolve({ data: b64(FILE_BYTES.slice(offset, offset + Number(args.length))), size: FILE_BYTES.length });
  };
  opening = () => Promise.resolve({ ok: true, doc: fakeDoc(3) });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.useRealTimers(); });

const flush = async () => { for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0)); };

async function mount(props: Record<string, unknown>): Promise<void> {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "files", pluginName: "Files", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "p", kind: "element", tag: "ui-pdf", props, events: ["load", "error"], children: [] } },
  ] });
  await flush();
}
const setProp = async (name: string, value: unknown) => {
  worker.emit({ t: "mutations", records: [{ op: "prop", id: "p", name, value }] });
  await flush();
};
const box = () => host.querySelector<HTMLElement>(".ui-pdf[data-node=p]");
const sheets = () => [...host.querySelectorAll<HTMLElement>("[data-page]")];
const sheet = (n: number) => host.querySelector<HTMLElement>(`[data-page="${n}"]`);
const drawn = () => sheets().filter((s) => s.querySelector("canvas")).map((s) => Number(s.dataset.page));
/** The pane is `width` CSS pixels wide: told to the observer of the pages' column. */
const resize = (width: number) => {
  for (const { cb, els } of resizeCallbacks) {
    const target = els.find((el) => el.closest(".ui-pdf"));
    if (target) cb([{ target, contentRect: { width } } as unknown as ResizeObserverEntry], {} as ResizeObserver);
  }
};
/** Pages `pages` come near the viewport (or leave it). */
const near = async (pages: number[], isNear = true) => {
  for (const { cb, els } of nearCallbacks) {
    const entries = [...els].filter((el) => pages.includes(Number((el as HTMLElement).dataset.page)))
      .map((target) => ({ target, isIntersecting: isNear }) as unknown as IntersectionObserverEntry);
    if (entries.length > 0) cb(entries, {} as IntersectionObserver);
  }
  await flush();
};
const events = (name: string) => worker.posted
  .filter((m): m is { t: string; node: string; name: string; payload: unknown } => (m as { t?: string }).t === "event" && (m as { name?: string }).name === name)
  .map((m) => m.payload);
const lastDoc = async () => (await openPdf.mock.results.at(-1)?.value as PdfOpen & { ok: true }).doc as FakeDoc;

const FILE = { label: "spec.pdf", source: "file.pdf", args: { path: "docs/spec.pdf" }, rev: "v1" };

describe("ui-pdf reads the document through the plugin's handler", () => {
  it("calls source with args, offset and length, opens the bytes, and sends load with the page count", async () => {
    await mount(FILE);
    expect(call).toHaveBeenCalledWith("file.pdf", { path: "docs/spec.pdf", offset: 0, length: 2_097_152 });
    expect(openPdf).toHaveBeenCalledWith(Uint8Array.from(FILE_BYTES));
    expect(box()?.dataset.phase).toBe("ready");
    expect(events("load")).toEqual([{ pages: 3 }]);
    expect(events("error")).toEqual([]);
    const region = host.querySelector("[role=region]");
    expect(region?.getAttribute("aria-label")).toBe("spec.pdf");
    expect(region?.getAttribute("tabindex")).toBe("0");
    expect(sheets().map((s) => s.getAttribute("aria-label"))).toEqual(["Page 1 of 3", "Page 2 of 3", "Page 3 of 3"]);
  });

  it("shows a quiet line while it reads", async () => {
    answer = () => new Promise(() => undefined);
    await mount(FILE);
    expect(box()?.dataset.phase).toBe("loading");
    expect(host.querySelector("output")?.textContent).toBe("Loading the document…");
  });

  it("reads again when rev changes, keeping the old document until the new one is open", async () => {
    await mount(FILE);
    const first = await lastDoc();
    let release: (() => void) | undefined;
    opening = () => new Promise((resolve) => { release = () => { resolve({ ok: true, doc: fakeDoc(5) }); }; });
    await setProp("label", "Spec");
    expect(call).toHaveBeenCalledTimes(1);
    await setProp("rev", "v2");
    expect(call).toHaveBeenCalledTimes(2);
    expect(sheets()).toHaveLength(3);
    expect(first.destroy).not.toHaveBeenCalled();
    release?.();
    await flush();
    expect(sheets()).toHaveLength(5);
    expect(first.destroy).toHaveBeenCalledTimes(1);
    expect(events("load")).toEqual([{ pages: 3 }, { pages: 5 }]);
  });

  it("clears the document at once when args change, and drops a document opened too late", async () => {
    await mount(FILE);
    const first = await lastDoc();
    const late: ((v: PdfOpen) => void)[] = [];
    opening = () => new Promise((resolve) => { late.push(resolve); });
    await setProp("args", { path: "docs/other.pdf" });
    expect(first.destroy).toHaveBeenCalledTimes(1);
    expect(box()?.dataset.phase).toBe("loading");
    await setProp("args", { path: "docs/third.pdf" });
    const stale = fakeDoc(2);
    late[0]?.({ ok: true, doc: stale });
    await flush();
    expect(stale.destroy).toHaveBeenCalledTimes(1);
    expect(box()?.dataset.phase).toBe("loading");
    late[1]?.({ ok: true, doc: fakeDoc(4) });
    await flush();
    expect(sheets()).toHaveLength(4);
  });

  it("ends the document when the view goes", async () => {
    await mount(FILE);
    const doc = await lastDoc();
    dispose?.();
    dispose = undefined;
    expect(doc.destroy).toHaveBeenCalledTimes(1);
  });
});

describe("ui-pdf draws the pages near the viewport, at the pane's width", () => {
  it("draws a page only once it is near, at the pane's width, with its own ratio", async () => {
    await mount(FILE);
    const doc = await lastDoc();
    resize(640);
    await flush();
    expect(doc.render).not.toHaveBeenCalled();
    expect(sheet(2)?.style.aspectRatio).toBe("600 / 800");
    await near([1, 2]);
    expect(doc.render.mock.calls.map(([n, w]) => [n, w])).toEqual([[1, 640], [2, 640]]);
    expect(drawn()).toEqual([1, 2]);
    expect(sheet(2)?.style.aspectRatio).toBe("600 / 400");
    expect(sheet(1)?.querySelector("canvas")?.getAttribute("aria-hidden")).toBe("true");
    expect(sheet(1)?.dataset.drawn).toBe("");
  });

  it("waits for a width before drawing, and lets a page's canvas go when it leaves", async () => {
    await mount(FILE);
    const doc = await lastDoc();
    await near([1]);
    expect(doc.render).not.toHaveBeenCalled();
    resize(500);
    await flush();
    expect(drawn()).toEqual([1]);
    await near([1], false);
    expect(drawn()).toEqual([]);
    expect(sheet(1)?.dataset.drawn).toBeUndefined();
  });

  it("draws the near pages again once the width settles, cancelling the drawing under way", async () => {
    await mount(FILE);
    const doc = await lastDoc();
    resize(400);
    await near([1]);
    vi.useFakeTimers();
    resize(450);
    resize(900);
    vi.advanceTimersByTime(149);
    expect(doc.render).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    vi.useRealTimers();
    await flush();
    expect(doc.render.mock.calls.map(([n, w]) => [n, w])).toEqual([[1, 400], [1, 900]]);
    expect(doc.cancels).toBe(1);
  });

  it("keeps a page blank that pdf.js cannot draw", async () => {
    opening = () => {
      const doc = fakeDoc(2);
      doc.render.mockImplementation(() => ({ done: Promise.reject(new Error("bad page")), cancel: () => undefined }));
      return Promise.resolve({ ok: true, doc });
    };
    await mount(FILE);
    resize(300);
    await near([1, 2]);
    expect(drawn()).toEqual([]);
    expect(events("error")).toEqual([]);
  });

  it("keeps a page's old canvas while the new document's is drawn, and blanks it if that fails", async () => {
    await mount(FILE);
    resize(300);
    await near([2]);
    expect(sheet(2)?.style.aspectRatio).toBe("600 / 400");
    let fail: (() => void) | undefined;
    opening = () => {
      const doc = fakeDoc(3);
      doc.render.mockImplementation(() => ({ done: new Promise((_r, reject) => { fail = () => { reject(new Error("bad page")); }; }), cancel: () => undefined }));
      return Promise.resolve({ ok: true, doc });
    };
    await setProp("rev", "v2");
    expect(fail).toBeDefined();
    expect(drawn()).toEqual([2]);
    fail?.();
    await flush();
    expect(drawn()).toEqual([]);
    expect(sheet(2)?.style.aspectRatio).toBe("600 / 800");
  });
});

describe("ui-pdf in a tab", () => {
  it("fills the tab's page, so its own scroll scrolls and not the tab", async () => {
    const found = /@custom-variant fills \((.*)\);/.exec(tailwindCss)?.[1];
    expect(found).toContain(".ui-pdf");
    await mount(FILE);
    expect(host.matches((found ?? "").replace(/^&/, "*"))).toBe(true);
  });
});

describe("ui-pdf refuses what it cannot show", () => {
  const refused = async (code: string, message?: string) => {
    await mount(FILE);
    expect(box()?.dataset.phase).toBe("failed");
    expect(sheets()).toEqual([]);
    expect(host.querySelector("[role=note]")?.textContent).toMatch(/^spec\.pdf could not be shown\./);
    expect(events("error")).toEqual([message === undefined ? expect.objectContaining({ code }) : { code, message }]);
    expect(events("load")).toEqual([]);
  };

  it("passes on the handler's own error code", async () => {
    answer = () => Promise.reject(new RpcFailure({ code: HANDLER_ERROR, message: "handler failed", data: { code: "not-found", message: "No such file." } }));
    await refused("not-found", "No such file.");
    expect(host.querySelector("[role=note]")?.textContent).toBe("spec.pdf could not be shown. No such file.");
  });

  it("refuses a document over the cap, and data that is not base64", async () => {
    answer = () => Promise.resolve({ data: "", size: 64 * 1024 * 1024 + 1 });
    await refused("too-large");
    dispose?.();
    answer = () => Promise.resolve({ data: "AA\"x", size: 3 });
    worker = new FakeWorker();
    await refused("bad-base64");
  });

  it("tells password and decode from pdf.js", async () => {
    opening = () => Promise.resolve({ ok: false, code: "password", message: "The document is protected by a password." });
    await refused("password", "The document is protected by a password.");
    dispose?.();
    worker = new FakeWorker();
    opening = () => Promise.resolve({ ok: false, code: "decode", message: "The document could not be read as a PDF." });
    await refused("decode");
  });

  it("calls nothing for props that cannot read, and drops the document on a failed rev", async () => {
    await mount({ label: "x", source: "../etc" });
    expect(call).not.toHaveBeenCalled();
    expect(events("error")).toEqual([expect.objectContaining({ code: "bad-props" })]);
    dispose?.();
    worker = new FakeWorker();
    await mount(FILE);
    const doc = await lastDoc();
    answer = () => Promise.resolve("nope");
    await setProp("rev", "v2");
    expect(doc.destroy).toHaveBeenCalledTimes(1);
    expect(events("error")).toEqual([expect.objectContaining({ code: "bad-answer" })]);
    expect(host.querySelector("[role=note]")?.textContent).toMatch(/^spec\.pdf could not be shown\./);
  });
});
