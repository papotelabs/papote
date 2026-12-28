// What the file pane (filePane.ts) previews instead of the editor: an image (imagePreview.ts) or a
// PDF (pdfPreview.ts). It keeps which file is one, builds the node the body shows, and says what a
// new `file.info` of it asks of the pane when the file changes on disk (`follow`). The pane keeps
// the rest: the body shown, the mode of an SVG's switch, the disk watch.

import type { ElementNode, MutationRecord } from "@papote/plugin/view";
import { isFileInfo, type PdfInfo, type PreviewInfo } from "../shared/types.ts";
import { ImagePreview, previewOf } from "./imagePreview.ts";
import { PdfPreview, pdfOf } from "./pdfPreview.ts";
import { call } from "./root.ts";
import type { Strings } from "./strings.ts";

/**
 * What a new `file.info` of the file previewed asks: open it again as what it now is (`reopen`),
 * drop an SVG's switch (`unswitch`: no longer an image, its code shown), or take the records of
 * the preview drawn and the version the disk watch now compares with. Null: nothing to do.
 */
export type Follow = "reopen" | "unswitch" | { records: MutationRecord[]; version: string } | null;

/** What a change of the file previewed needs of the pane (`changed`). */
export interface PreviewPane {
  /** Whether the pane still shows the file, as when the change was told. */
  still(): boolean;
  /** The kind of body shown. */
  kind(): string;
  /** Opens the file again, as what it now is. */
  reopen(): void;
  /** An SVG that is no longer an image: its switch goes, its code stays. */
  unswitch(): void;
  /** The preview drawn follows the disk: the version the disk watch now compares with, and its records. */
  update(version: string, records: MutationRecord[]): void;
}

const isSvg = (i: PreviewInfo) => i.mime === "image/svg+xml";

export class PanePreview {
  /** The file shown, while it is an image to preview (a raster image, or an SVG with its switch). */
  image: PreviewInfo | null = null;
  /** The file shown, while it is a PDF to show. */
  pdf: PdfInfo | null = null;
  /** The preview drawn, while the body shows one. */
  private drawn: ImagePreview | PdfPreview | null = null;
  /** A change on disk whose `file.info` failed: the preview may be behind the disk until it is read again. */
  stale = false;
  private readonly strings: () => Strings;

  constructor(strings: () => Strings) {
    this.strings = strings;
  }

  /** Whether the file shown is previewed, or may be (an SVG shown as its code). */
  get active(): boolean {
    return this.image !== null || this.pdf !== null;
  }

  /** Another file is shown: nothing of this one is kept. */
  reset(): void {
    this.image = null;
    this.pdf = null;
    this.drawn = null;
    this.stale = false;
  }

  /**
   * Whether Refresh opens the file again rather than compare its version: a change missed
   * (`stale`), or a PDF drawn that could not be read (a failed `file.pdf` is asked again only by
   * a new `ui-pdf`). A healthy preview stays mounted.
   */
  get retry(): boolean {
    return this.stale || (this.drawn instanceof PdfPreview && this.drawn.broken);
  }

  /** The body was redrawn: the preview drawn is gone. */
  left(): void {
    this.drawn = null;
  }

  /** The node of the preview of `path`, built anew, with the version it shows; null when it is none. */
  node(path: string, kind: "image" | "pdf"): { node: ElementNode; version: string } | null {
    if (kind === "pdf" && this.pdf) {
      const drawn = new PdfPreview(path, this.pdf, this.strings);
      this.drawn = drawn;
      return { node: drawn.node, version: this.pdf.version };
    }
    if (kind === "image" && this.image) {
      const drawn = new ImagePreview(path, this.image, this.strings);
      this.drawn = drawn;
      return { node: drawn.node, version: this.image.version };
    }
    return null;
  }

  /** The words changed: the facts of the preview drawn. */
  relabel(): MutationRecord[] {
    return this.drawn?.relabel() ?? [];
  }

  /**
   * The file previewed changed on disk, or an SVG's Preview was chosen: `file.info` again, and the
   * pane does what `follow` asks. Nothing once the pane moved on (`still`).
   */
  async changed(path: string, pane: PreviewPane): Promise<void> {
    if (!pane.still() || !this.active) return;
    let info: unknown;
    try {
      info = await call<unknown>("file.info", { path });
    } catch {
      // Gone or unreadable: the next look says so, as for any file shown; Refresh asks again.
      if (pane.still()) this.stale = true;
      return;
    }
    if (!pane.still() || !this.active) return;
    const next = this.follow(path, info, pane.kind());
    if (next === "reopen") pane.reopen();
    else if (next === "unswitch") pane.unswitch();
    else if (next !== null) pane.update(next.version, next.records);
  }

  /** `info`, a new `file.info` of `path`, while the body shows `shown`: what it asks of the pane. */
  follow(path: string, info: unknown, shown: string): Follow {
    const known = isFileInfo(info) ? info : null;
    this.stale = false;
    if (this.pdf !== null) {
      const next = known ? pdfOf(known) : null;
      if (next === null) return "reopen";
      this.pdf = next;
      return this.drawn instanceof PdfPreview ? { records: this.drawn.update(next), version: next.version } : null;
    }
    if (this.image === null) return null;
    const next = known ? previewOf(path, known) : null;
    // Now an SVG, or no longer one: it opens again as what it is.
    if (next !== null && isSvg(next) !== isSvg(this.image)) return "reopen";
    if (next === null) {
      if (shown === "image") return "reopen";
      this.image = null;
      return "unswitch";
    }
    this.image = next;
    return shown === "image" && this.drawn instanceof ImagePreview ? { records: this.drawn.update(next), version: next.version } : null;
  }
}
