// An image in the file pane (filePane.ts): `ui-image` fed by the backend's `file.image { path }`.
// The shell calls the handler itself, so the bytes never reach this worker. Its `rev` is the
// file's version: a change on disk is fetched again, the old image kept until the new one comes.
// Above it, a line of facts: "PNG image · 1440 × 900 · 172 kB", the pixels from `load`.
//
// A raster image opens straight here. An SVG is text: it opens in the editor, and this is the
// Preview side of its Code | Preview switch. Whether a file is previewed is shared/types.ts's
// (`isPreviewable`); the words of an image too large to preview are paneNodes.ts's.

import type { ImageMime } from "@papote/plugin";
import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { IMAGE_SOURCE, isPreviewable, type FileInfo, type PreviewInfo } from "../shared/types.ts";
import { nameOf } from "./address.ts";
import { atRoot } from "./root.ts";
import { edged } from "./box.ts";
import { isMarkdown } from "./markdown.ts";
import type { Key, Strings } from "./strings.ts";

/** The image the pane previews for `path`, or null. A `.md` file stays Markdown, whatever its first bytes. */
export function previewOf(path: string, info: FileInfo): PreviewInfo | null {
  return isPreviewable(info) && (info.binary || !isMarkdown(path)) ? info : null;
}

const TYPE_KEYS: Record<ImageMime, Key> = {
  "image/png": "imagePng",
  "image/jpeg": "imageJpeg",
  "image/webp": "imageWebp",
  "image/gif": "imageGif",
  "image/svg+xml": "imageSvg",
};

/** An image's natural size, in CSS pixels. */
export interface Pixels {
  width: number;
  height: number;
}

const isSide = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v > 0 && v <= 1_000_000;

/** The size a `load` event carries; null for anything else (a shell of another version may send another shape). */
export function pixelsOf(payload: unknown): Pixels | null {
  if (typeof payload !== "object" || payload === null) return null;
  const { width, height } = payload as { width?: unknown; height?: unknown };
  return isSide(width) && isSide(height) ? { width, height } : null;
}

/** The facts line: its type, its pixels once known, its size. */
export function imageFacts(s: Strings, mime: ImageMime, bytes: number, pixels: Pixels | null): string {
  const type = s.t(TYPE_KEYS[mime]);
  const size = s.size(bytes);
  if (pixels === null) return s.t("imageFacts", { type, size });
  return s.t("imageFactsPixels", { type, size, pixels: s.t("imagePixels", { width: s.count(pixels.width), height: s.count(pixels.height) }) });
}

/** One image file shown: its node, built once, and its facts, refilled alone. */
export class ImagePreview {
  readonly node: ElementNode<"ui-stack">;
  private readonly image: ElementNode<"ui-image">;
  /** The facts' box: built with its line, which is replaced alone. */
  private readonly facts: ElementNode<"ui-stack">;
  private info: PreviewInfo;
  private pixels: Pixels | null = null;
  private failed = false;
  private readonly strings: () => Strings;

  constructor(path: string, info: PreviewInfo, strings: () => Strings) {
    this.info = info;
    this.strings = strings;
    this.image = el("ui-image", { label: nameOf(path), source: IMAGE_SOURCE, args: atRoot({ path }), rev: info.version, backdrop: "checker" }, [], {
      load: (payload) => {
        this.failed = false;
        this.pixels = pixelsOf(payload);
        send(...this.factsRecords());
      },
      error: () => {
        this.failed = true;
        this.pixels = null;
        send(...this.factsRecords());
      },
    });
    this.facts = el("ui-stack", { gap: 0 }, [this.factsNode()]);
    this.node = el("ui-stack", { gap: 0 }, [this.facts, this.image]);
  }

  /** The file changed on disk, still an image to preview: fetch it again, and say its new size. */
  update(info: PreviewInfo): MutationRecord[] {
    const fetch = info.version !== this.info.version;
    this.info = info;
    return [...(fetch ? [setProp(this.image, "rev", info.version)] : []), ...this.factsRecords()];
  }

  /** The words changed. */
  relabel(): MutationRecord[] {
    return this.factsRecords();
  }

  private factsRecords(): MutationRecord[] {
    return [remove(this.facts, 0), insert(this.facts, 0, this.factsNode())];
  }

  private factsNode(): ElementNode {
    const s = this.strings();
    const line = el("ui-text", { emphasis: "low" }, [imageFacts(s, this.info.mime, this.info.size, this.pixels)]);
    const failed = this.failed ? [el("ui-text", { tone: "warning" }, [s.t("imageFailed")])] : [];
    return edged(el("ui-stack", { gap: 1 }, [line, ...failed]));
  }
}
