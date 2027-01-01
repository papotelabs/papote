// A drawing (an SVG already cleaned: svgClean.ts) with zoom, pan and maximise (wiki: Diagrams
// plugin › What the person sees). Used by fenced blocks drawn as diagrams and by `ui-svg`. The
// figure, its gestures, toolbar, keys and maximised dialog are ZoomFigure.tsx's and ZoomPane.tsx's,
// shared with raster images (ImageViewer.tsx); see there for what the person can do.
//
// - In the document: fitted to the column (never wider than drawn, at most 70% of the window's
//   height), centred.
// - A drawing someone else made is drawn in a shadow root on the stage (drawingRoot.ts), so its
//   `<style>` stays inside it; only a drawing the shell made itself (`inPage`) is in the page.

import type { JSX } from "solid-js";
import { drawInShadow } from "./drawingRoot";
import { ZoomFigure } from "./ZoomFigure";
import { naturalSize, type Size } from "./zoom";

export interface DiagramViewerProps {
  svg: SVGSVGElement;
  label: string;
  /** Shown in the corner (`mermaid`); none for a `ui-svg`. */
  lang?: string;
  /** `width` (the default): fitted to the column; `none`: drawn at its own size, cut by the column. */
  fit?: "width" | "none";
  /** Without zoom: the drawing alone, fitted, with no toolbar nor gestures. */
  zoom?: boolean;
  /**
   * A drawing the shell made itself, of shell classes and text nodes (RemoteGraph): drawn in the
   * page, where its classes apply and its nodes' clicks reach the page. Any other drawing (a
   * view's or a frame's SVG, cleaned) is drawn in a shadow root, where its `<style>` stays.
   */
  inPage?: boolean;
  /** The owner's name (useKept.ts): the zoom and pan are kept under it (ZoomFigure.tsx). */
  keep?: string;
  /** Where in the owner the drawing is (a document's `pre2.`). */
  keepAt?: string;
}

/** The drawing's own size, read once; its width and height set to it so the stage scales it. */
function prepare(svg: SVGSVGElement): Size {
  const size = naturalSize(svg.getAttribute("viewBox"), svg.getAttribute("width"), svg.getAttribute("height")) ?? { w: 800, h: 600 };
  svg.setAttribute("width", String(size.w));
  svg.setAttribute("height", String(size.h));
  svg.style.removeProperty("max-width");
  return size;
}

export function DiagramViewer(props: DiagramViewerProps) {
  // One drawing per viewer: a new one comes with a new viewer (MarkdownDiagram's Match).
  // eslint-disable-next-line solid/reactivity
  const size = prepare(props.svg);
  // A small picture without zoom (a meter, a sparkline) is drawn at its own height, with no frame.
  // eslint-disable-next-line solid/reactivity -- one drawing per viewer, as `size` above.
  const bare = props.zoom === false && size.h < 48;
  const docHeight = (width: number) => {
    const scale = props.fit === "none" ? 1 : Math.min(1, width / size.w);
    return Math.max(bare ? 1 : 48, Math.min(size.h * scale, window.innerHeight * 0.7));
  };
  const draw = (): JSX.Element => {
    const svg = props.svg;
    return props.inPage === true ? svg : <div ref={(host) => { drawInShadow(host, svg); }} />;
  };
  return (
    <ZoomFigure
      label={props.label}
      size={size}
      draw={draw}
      height={docHeight}
      zoom={props.zoom}
      bare={bare}
      lang={props.lang}
      attrs={{ "data-diagram": props.lang ?? "svg" }}
      keep={props.keep}
      keepAt={props.keepAt}
    />
  );
}
