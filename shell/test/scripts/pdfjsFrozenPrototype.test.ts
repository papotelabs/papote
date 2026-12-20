// pdf.js under a frozen Object.prototype: the desktop app freezes it in the main frame before the
// page runs (crates/papote-app/src/init_scripts.rs), and a library that assigns `toString` or
// `constructor` on a plain object then throws (xterm did, see xtermFrozenPrototype.test.ts). The
// module `ui-pdf` loads in the main frame is opened in a child Node that freezes Object.prototype
// first, with the options ui/plugins/pdfEngine.ts gives: a two-page document reads (its page count
// and each page's size), a locked one fails with the PasswordException pdfEngine.ts tells as
// `password`, and bytes that are no PDF fail. (Node also lacks `Promise.try`, as an older WebKit
// does: the legacy build brings it.)

import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { minimalPdf } from "../pdfFixture";

const require = createRequire(import.meta.url);
// The legacy build, as ui/plugins/pdfEngine.ts loads it (the modern one needs `Promise.try`).
const pdfjs = pathToFileURL(require.resolve("pdfjs-dist/legacy/build/pdf.mjs")).href;
const worker = pathToFileURL(require.resolve("pdfjs-dist/legacy/build/pdf.worker.mjs")).href;
const base64 = (text: string) => Buffer.from(text, "latin1").toString("base64");

describe("pdf.js under a frozen Object.prototype", () => {
  it("reads a document, and tells a locked one and one that is no PDF", () => {
    const script = `
      Object.freeze(Object.prototype);
      const { getDocument, GlobalWorkerOptions, VerbosityLevel } = await import(${JSON.stringify(pdfjs)});
      GlobalWorkerOptions.workerSrc = ${JSON.stringify(worker)};
      const open = (b64) => getDocument({
        data: Uint8Array.from(Buffer.from(b64, "base64")), enableXfa: false, useWasm: false, useWorkerFetch: false,
        disableWorkerRendering: true, disableRange: true, disableStream: true, disableAutoFetch: true, verbosity: VerbosityLevel.ERRORS,
      });
      const task = open(${JSON.stringify(base64(minimalPdf([[200, 100], [300, 400]])))});
      const doc = await task.promise;
      const sizes = [];
      for (let n = 1; n <= doc.numPages; n++) {
        const v = (await doc.getPage(n)).getViewport({ scale: 1 });
        sizes.push([v.width, v.height]);
      }
      await task.destroy();
      const failure = async (b64) => { const t = open(b64); try { await t.promise; return "opened"; } catch (e) { return e.name; } finally { await t.destroy(); } };
      const locked = await failure(${JSON.stringify(base64(minimalPdf([[200, 100]], true)))});
      const garbage = await failure(${JSON.stringify(base64("<html><script>alert(1)</script></html>"))});
      process.stdout.write(JSON.stringify({ pages: doc.numPages, sizes, locked, garbage }));
    `;
    const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8", timeout: 60_000 });
    if (r.error) throw r.error;
    expect(r.stderr).not.toMatch(/read only property|TypeError/);
    expect(JSON.parse(r.stdout || "null")).toEqual({ pages: 2, sizes: [[200, 100], [300, 400]], locked: "PasswordException", garbage: "InvalidPDFException" });
  }, 70_000);
});
