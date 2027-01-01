// How a file the file pane (filePane.ts) opens is shown, from what `file.info` said of it. A file
// over `maxOpenMB` opens in the editor's window mode, read-only, a page at a time. A raster image
// or a PDF opens straight as its preview; only an SVG, which is text, has the switch. A PDF too
// large to show says so under the binary line, whatever its bytes.

import type { FileInfo } from "../shared/types.ts";
import { previewOf } from "./imagePreview.ts";
import { pdfOf } from "./pdfPreview.ts";

type Image = ReturnType<typeof previewOf>;

/** A PDF or raster image previewed, a binary file's line, or text in the editor (an SVG with its image). */
export type Opening =
  | { kind: "pdf"; pdf: NonNullable<ReturnType<typeof pdfOf>> }
  | { kind: "image"; image: NonNullable<Image> }
  | { kind: "binary" }
  | { kind: "text"; image: Image };

/** How `path`, which `info` describes, opens. */
export function openingOf(path: string, info: FileInfo): Opening {
  const pdf = pdfOf(info);
  if (pdf) return { kind: "pdf", pdf };
  const image = previewOf(path, info);
  if (image && image.mime !== "image/svg+xml") return { kind: "image", image };
  if (info.binary || info.pdf === true) return { kind: "binary" };
  return { kind: "text", image };
}
