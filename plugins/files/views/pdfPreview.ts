// A PDF in the file pane (filePane.ts): `ui-pdf` fed by the backend's `file.pdf { path, offset,
// length }`, which the shell calls itself a slice at a time, so the bytes never reach this worker.
// Its `rev` is the file's version: a change on disk is read again, the old document kept until the
// new one is ready. Above it, a line of facts: "PDF document · 12 pages · 1.4 MB", the pages from
// `load`; a warning line under it when the document could not be shown (`error`).
//
// View and scroll only: no editor, no switch, no Save. Whether a file is shown is shared/types.ts's
// (`isShownPdf`); the words of a PDF too large to show are paneNodes.ts's.

import { MAX_PDF_BYTES } from "@papote/plugin";
import { el, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { PDF_SOURCE, isShownPdf, type FileInfo, type PdfInfo } from "../shared/types.ts";
import { nameOf } from "./address.ts";
import { FactsFrame, type Facts } from "./facts.ts";
import { keepName } from "./keptFiles.ts";
import { atRoot, docId } from "./root.ts";
import type { Strings } from "./strings.ts";

/** The PDF the pane shows for `info`, or null. */
export const pdfOf = (info: FileInfo): PdfInfo | null => (isShownPdf(info) ? info : null);

/** The pages a `load` event carries; null for anything else (a shell of another version may send another shape). */
export function pagesOf(payload: unknown): number | null {
  if (typeof payload !== "object" || payload === null) return null;
  const { pages } = payload as { pages?: unknown };
  return typeof pages === "number" && Number.isInteger(pages) && pages > 0 && pages <= 1_000_000 ? pages : null;
}

/** The code an `error` event carries (`password`, `too-large`…); `""` for anything else. */
export function codeOf(payload: unknown): string {
  if (typeof payload !== "object" || payload === null) return "";
  const { code } = payload as { code?: unknown };
  return typeof code === "string" ? code : "";
}

/** The facts line: its type, its pages once known, its size. */
export function pdfFacts(s: Strings, bytes: number, pages: number | null): string {
  const type = s.t("pdfDocument");
  const size = s.size(bytes);
  if (pages === null) return s.t("pdfFacts", { type, size });
  return s.t("pdfFactsPages", { type, size, pages: s.plural("pdfPages", pages, { count: s.count(pages) }) });
}

/** The warning line for an `error`'s code. */
export function pdfProblem(s: Strings, code: string): string {
  if (code === "password") return s.t("pdfPassword");
  if (code === "too-large") return s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) });
  return s.t("pdfFailed");
}

/** One PDF file shown: its node, built once, and its facts, refilled alone. */
export class PdfPreview {
  readonly node: ElementNode<"ui-stack">;
  private readonly pdf: ElementNode<"ui-pdf">;
  private readonly frame: FactsFrame;
  private info: PdfInfo;
  private pages: number | null = null;
  /** The code of the last `error`, until the next `load`; null while none. */
  private failed: string | null = null;
  private readonly strings: () => Strings;

  constructor(path: string, info: PdfInfo, strings: () => Strings) {
    this.info = info;
    this.strings = strings;
    // `keep`: the shell brings the page read back for this file of this root.
    this.pdf = el("ui-pdf", { label: nameOf(path), source: PDF_SOURCE, args: atRoot({ path }), rev: info.version, keep: keepName("pdf:", docId(path)) }, [], {
      load: (payload) => {
        this.failed = null;
        this.pages = pagesOf(payload);
        send(...this.frame.records());
      },
      error: (payload) => {
        this.failed = codeOf(payload);
        this.pages = null;
        send(...this.frame.records());
      },
    });
    this.frame = new FactsFrame(this.pdf, () => this.facts());
    this.node = this.frame.node;
  }

  /** The file changed on disk, still a PDF to show: read it again, and say its new size. */
  update(info: PdfInfo): MutationRecord[] {
    const reread = info.version !== this.info.version ? [setProp(this.pdf, "rev", info.version)] : [];
    this.info = info;
    return [...reread, ...this.frame.records()];
  }

  /** Whether the document could not be shown (an `error` since the last `load`). */
  get broken(): boolean {
    return this.failed !== null;
  }

  /** The words changed. */
  relabel(): MutationRecord[] {
    return this.frame.records();
  }

  private facts(): Facts {
    const s = this.strings();
    return { line: pdfFacts(s, this.info.size, this.pages), problem: this.failed === null ? null : pdfProblem(s, this.failed) };
  }
}
