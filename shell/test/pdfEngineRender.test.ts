// @vitest-environment jsdom
// How `ui-pdf` asks pdf.js (ui/plugins/pdfEngine.ts), with pdf.js faked: the options a document is
// opened with (bytes, no XFA, no WebAssembly, no fetch), a password told from other failures, the
// pixels a page gets within the canvas cap, and a page drawn on a canvas of its own at the width
// and ratio asked, cancelled quietly, its own failures passed on. The real pdf.js opens documents
// in test/scripts/pdfjsFrozenPrototype.test.ts.

import { beforeEach, describe, expect, it, vi } from "vitest";

const { RenderingCancelledException, PasswordException, getDocument } = vi.hoisted(() => ({
  RenderingCancelledException: class extends Error {},
  PasswordException: class extends Error {},
  getDocument: vi.fn(),
}));
vi.mock("pdfjs-dist/legacy/build/pdf.mjs", () => ({
  AnnotationMode: { ENABLE: 1 },
  GlobalWorkerOptions: { workerSrc: "" },
  PasswordException,
  RenderingCancelledException,
  VerbosityLevel: { ERRORS: 0 },
  getDocument: (...args: unknown[]) => getDocument(...args) as unknown,
}));

const { MAX_CANVAS_PIXELS, documentOf, openPdf, pixelScale } = await import("../src/ui/plugins/pdfEngine");
const { GlobalWorkerOptions } = await import("pdfjs-dist/legacy/build/pdf.mjs");

/** A page of 600 × 800 points whose drawing ends as `drawing` does. */
function fakePage(drawing: () => Promise<void>) {
  return {
    getViewport: ({ scale }: { scale: number }) => ({ width: 600 * scale, height: 800 * scale }),
    render: vi.fn<(params: { canvas: HTMLCanvasElement; annotationMode: number; background: string }) => { promise: Promise<void>; cancel: () => void }>(
      () => ({ promise: drawing(), cancel: vi.fn() }),
    ),
    cleanup: vi.fn(),
  };
}
function fakeTask(page: ReturnType<typeof fakePage>, pages = 2) {
  const proxy = { numPages: pages, getPage: vi.fn(() => Promise.resolve(page)) };
  const task = { promise: Promise.resolve(proxy), destroy: vi.fn(() => Promise.resolve()) };
  return { proxy, task };
}
/** {@link documentOf} over the fakes, which stand for pdf.js's classes. */
const docOf = (f: ReturnType<typeof fakeTask>) => documentOf(
  f.task as unknown as Parameters<typeof documentOf>[0],
  f.proxy as unknown as Parameters<typeof documentOf>[1],
  { width: 600, height: 800 },
);

beforeEach(() => { getDocument.mockReset(); });

describe("openPdf", () => {
  it("serves the worker from the app, and opens the bytes with nothing that fetches or runs", async () => {
    expect(GlobalWorkerOptions.workerSrc).toMatch(/pdf\.worker\.min\.mjs/);
    const { task } = fakeTask(fakePage(() => Promise.resolve()), 4);
    getDocument.mockReturnValue(task);
    const bytes = new Uint8Array([1, 2, 3]);
    const opened = await openPdf(bytes);
    expect(opened).toMatchObject({ ok: true, doc: { pages: 4, first: { width: 600, height: 800 } } });
    const params = getDocument.mock.calls[0]?.[0] as Record<string, unknown>;
    expect(params).toMatchObject({ data: bytes, enableXfa: false, useWasm: false, useWorkerFetch: false, disableWorkerRendering: true });
    expect(params).not.toHaveProperty("url");
    expect(params).not.toHaveProperty("cMapUrl");
    expect(params).not.toHaveProperty("standardFontDataUrl");
  });

  it("tells a password from any other failure, and ends the task", async () => {
    const locked = { promise: Promise.reject(new PasswordException("locked")), destroy: vi.fn(() => Promise.resolve()) };
    getDocument.mockReturnValue(locked);
    expect(await openPdf(new Uint8Array())).toMatchObject({ ok: false, code: "password" });
    expect(locked.destroy).toHaveBeenCalled();
    getDocument.mockReturnValue({ promise: Promise.reject(new Error("Invalid PDF structure.")), destroy: () => Promise.reject(new Error("gone")) });
    expect(await openPdf(new Uint8Array())).toMatchObject({ ok: false, code: "decode" });
  });
});

describe("pixelScale", () => {
  it("fits the page to the width at the device's ratio", () => {
    expect(pixelScale({ width: 600, height: 800 }, 300, 2)).toBe(1);
    expect(pixelScale({ width: 600, height: 800 }, 900, 1)).toBe(1.5);
  });

  it("keeps a page's canvas within the cap", () => {
    const size = { width: 600, height: 6000 };
    const scale = pixelScale(size, 1200, 3);
    expect(scale).toBeLessThan(6);
    expect(size.width * size.height * scale * scale).toBeCloseTo(MAX_CANVAS_PIXELS);
  });
});

describe("a page drawn", () => {
  it("gets a canvas of its own, as wide as asked times the ratio, on a white background", async () => {
    const page = fakePage(() => Promise.resolve());
    const fakes = fakeTask(page);
    const { task, proxy } = fakes;
    const doc = docOf(fakes);
    const drawn = await doc.render(2, 300, 2).done;
    expect(proxy.getPage).toHaveBeenCalledWith(2);
    expect(drawn?.size).toEqual({ width: 600, height: 800 });
    expect([drawn?.canvas.width, drawn?.canvas.height]).toEqual([600, 800]);
    expect(page.render.mock.calls[0]?.[0]).toMatchObject({ canvas: drawn?.canvas, annotationMode: 1, background: "#ffffff" });
    doc.destroy();
    expect(task.destroy).toHaveBeenCalled();
  });

  it("answers null when cancelled, before or while it draws", async () => {
    let fail: (e: unknown) => void = () => undefined;
    const page = fakePage(() => new Promise((_r, reject) => { fail = reject; }));
    const doc = docOf(fakeTask(page));
    const early = doc.render(1, 300, 1);
    early.cancel();
    expect(await early.done).toBeNull();
    expect(page.render).not.toHaveBeenCalled();

    const late = doc.render(1, 300, 1);
    await vi.waitFor(() => { expect(page.render).toHaveBeenCalledTimes(1); });
    late.cancel();
    const drawing = page.render.mock.results[0];
    expect(drawing?.type === "return" ? drawing.value.cancel : null).toHaveBeenCalled();
    fail(new RenderingCancelledException("cancelled"));
    expect(await late.done).toBeNull();
  });

  it("passes on a failure of its own, and a cancel pdf.js reports unasked", async () => {
    let failure: Error = new Error("bad page");
    const page = fakePage(() => Promise.reject(failure));
    const doc = docOf(fakeTask(page));
    await expect(doc.render(1, 300, 1).done).rejects.toThrow("bad page");
    failure = new RenderingCancelledException("cancelled");
    expect(await doc.render(1, 300, 1).done).toBeNull();
  });

  it("lets the page's resources go once its last render settles, drawn, failed or cancelled", async () => {
    const ends: { resolve: () => void; reject: (e: unknown) => void }[] = [];
    const page = fakePage(() => new Promise<void>((resolve, reject) => { ends.push({ resolve, reject }); }));
    const doc = docOf(fakeTask(page));
    const left = doc.render(1, 300, 1);
    const replacement = doc.render(1, 600, 1);
    await vi.waitFor(() => { expect(ends).toHaveLength(2); });
    left.cancel();
    ends[0]?.reject(new RenderingCancelledException("cancelled"));
    expect(await left.done).toBeNull();
    // The replacement still draws: nothing is let go under it.
    expect(page.cleanup).not.toHaveBeenCalled();
    ends[1]?.resolve();
    expect(await replacement.done).not.toBeNull();
    expect(page.cleanup).toHaveBeenCalledTimes(1);

    const failing = doc.render(1, 300, 1);
    await vi.waitFor(() => { expect(ends).toHaveLength(3); });
    ends[2]?.reject(new Error("bad page"));
    await expect(failing.done).rejects.toThrow("bad page");
    expect(page.cleanup).toHaveBeenCalledTimes(2);

    const early = doc.render(1, 300, 1);
    early.cancel();
    expect(await early.done).toBeNull();
    expect(page.cleanup).toHaveBeenCalledTimes(3);
  });
});
