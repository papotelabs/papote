// `ui-pdf` in the contract (packages/plugin/src/pdf.ts): its entry in COMPONENTS, its props and
// events as types, the slice and the cap, and the checks the shell runs on the props and on each
// slice a handler answers.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { MAX_PDF_BYTES, MAX_PDF_CALLS, PDF_CHUNK_BYTES, checkPdfChunk, pdfPropsProblem, type PdfEvents, type PdfProps } from "../src/pdf";
import * as sdk from "../src/index";

/** `n` zero bytes as padded base64 (each 3 bytes are 4 `A`s). */
const b64 = (n: number): string => "AAAA".repeat(Math.floor(n / 3)) + (["", "AA==", "AAA="][n % 3] ?? "");
const FIRST = { offset: 0, length: PDF_CHUNK_BYTES };

describe("ui-pdf's entry", () => {
  it("takes label, source, args and rev; sends load and error; holds no children", () => {
    expect(COMPONENTS["ui-pdf"]).toEqual({ props: ["label", "source", "args", "rev"], events: ["load", "error"], children: false });
    expectTypeOf<ComponentProps["ui-pdf"]>().toEqualTypeOf<PdfProps>();
    expectTypeOf<ComponentEvents["ui-pdf"]>().toEqualTypeOf<PdfEvents>();
    expectTypeOf<PdfEvents["load"]>().toEqualTypeOf<{ pages: number }>();
  });

  it("exports the slice, the cap and the checks from the package's root", () => {
    expect(PDF_CHUNK_BYTES).toBe(2_097_152);
    expect(MAX_PDF_BYTES).toBe(67_108_864);
    expect(sdk.PDF_CHUNK_BYTES).toBe(PDF_CHUNK_BYTES);
    expect(sdk.checkPdfChunk).toBe(checkPdfChunk);
    expect(sdk.pdfPropsProblem).toBe(pdfPropsProblem);
  });

  it("keeps a whole slice's answer under its 4 MiB line, and the cap a whole number of slices", () => {
    expect(Math.ceil(PDF_CHUNK_BYTES / 3) * 4).toBeLessThan(3 * 1024 * 1024);
    expect(MAX_PDF_BYTES % PDF_CHUNK_BYTES).toBe(0);
    expect(MAX_PDF_CALLS).toBe(4 * (MAX_PDF_BYTES / PDF_CHUNK_BYTES));
  });
});

describe("pdfPropsProblem", () => {
  it("passes the props Files gives", () => {
    expect(pdfPropsProblem({ label: "spec.pdf", source: "file.pdf", args: { path: "docs/spec.pdf" }, rev: "v3" })).toBeNull();
    expect(pdfPropsProblem({ label: "x", source: "pdf", rev: 7 })).toBeNull();
    expect(pdfPropsProblem({ label: "x", source: "pdf", args: null, rev: null })).toBeNull();
  });

  it("refuses props that are no object, and a missing or blank label", () => {
    expect(pdfPropsProblem(null)).toMatch(/object/);
    expect(pdfPropsProblem({ source: "pdf" })).toMatch(/label/);
    expect(pdfPropsProblem({ label: "  ", source: "pdf" })).toMatch(/label/);
  });

  it("refuses a source that is no handler name", () => {
    for (const source of [undefined, "", "1x", "a..b", "a/b", "files.read; rm", 3]) {
      expect(pdfPropsProblem({ label: "x", source })).toMatch(/source/);
    }
  });

  it("refuses args that are not an object, and a rev neither text nor a finite number", () => {
    expect(pdfPropsProblem({ label: "x", source: "pdf", args: [1] })).toMatch(/args/);
    expect(pdfPropsProblem({ label: "x", source: "pdf", args: "p" })).toMatch(/args/);
    expect(pdfPropsProblem({ label: "x", source: "pdf", rev: Number.POSITIVE_INFINITY })).toMatch(/rev/);
    expect(pdfPropsProblem({ label: "x", source: "pdf", rev: { v: 1 } })).toMatch(/rev/);
  });
});

describe("checkPdfChunk", () => {
  it("takes a whole file in one slice, and counts its bytes", () => {
    expect(checkPdfChunk({ data: b64(10), size: 10 }, FIRST)).toEqual({ ok: true, data: b64(10), bytes: 10, size: 10 });
  });

  it("takes a slice shorter than asked, and the last one up to the size", () => {
    expect(checkPdfChunk({ data: b64(4), size: 10 }, { offset: 0, length: 8 })).toMatchObject({ ok: true, bytes: 4 });
    expect(checkPdfChunk({ data: b64(2), size: 10 }, { offset: 8, length: 8, size: 10 })).toMatchObject({ ok: true, bytes: 2 });
  });

  it("takes an empty file, and nothing at the end", () => {
    expect(checkPdfChunk({ data: "", size: 0 }, FIRST)).toEqual({ ok: true, data: "", bytes: 0, size: 0 });
  });

  it("refuses an answer that is not { data, size }", () => {
    for (const answer of [null, "AAAA", [], { data: "AAAA" }, { size: 3 }, { data: 1, size: 3 }, { data: "AAAA", size: "3" }]) {
      expect(checkPdfChunk(answer, FIRST)).toMatchObject({ ok: false, code: "bad-answer" });
    }
  });

  it("refuses a size that is no whole number of bytes", () => {
    for (const size of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY, 2 ** 60]) {
      expect(checkPdfChunk({ data: "AAAA", size }, FIRST)).toMatchObject({ ok: false, code: "bad-answer" });
    }
  });

  it("refuses a size other than the first answer's", () => {
    expect(checkPdfChunk({ data: b64(3), size: 11 }, { offset: 3, length: 3, size: 10 })).toMatchObject({ ok: false, code: "changed" });
  });

  it("refuses a size over the cap before reading the data", () => {
    expect(checkPdfChunk({ data: "not base64 at all", size: MAX_PDF_BYTES + 1 }, FIRST)).toEqual({ ok: false, code: "too-large", message: "The document is over 64 MB." });
    expect(checkPdfChunk({ data: b64(3), size: MAX_PDF_BYTES }, FIRST)).toMatchObject({ ok: true });
    expect(checkPdfChunk({ data: b64(3), size: 11 }, FIRST, 10)).toMatchObject({ ok: false, code: "too-large", message: "The document is over 0 MB." });
  });

  it("refuses more bytes than asked or than the file has left", () => {
    expect(checkPdfChunk({ data: b64(9), size: 20 }, { offset: 0, length: 8 })).toMatchObject({ ok: false, code: "bad-answer" });
    expect(checkPdfChunk({ data: b64(5), size: 10 }, { offset: 6, length: 8, size: 10 })).toMatchObject({ ok: false, code: "bad-answer" });
    // Far over: refused on its length, before the pattern runs.
    expect(checkPdfChunk({ data: `${b64(300)}!`, size: 1000 }, { offset: 0, length: 3 })).toMatchObject({ ok: false, code: "bad-answer" });
  });

  it("refuses an empty slice before the end", () => {
    expect(checkPdfChunk({ data: "", size: 10 }, { offset: 4, length: 6, size: 10 })).toEqual({ ok: false, code: "bad-answer", message: "The handler answered no bytes before the end of the document." });
  });

  it("refuses data that is not padded base64", () => {
    for (const data of ["AA", "AAA", "AA\"x", "AA==AA==", "A A=", "AAAA\n", "AAA-"]) {
      expect(checkPdfChunk({ data, size: 6 }, FIRST)).toMatchObject({ ok: false, code: "bad-base64" });
    }
  });
});
