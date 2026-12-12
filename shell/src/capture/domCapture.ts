// Papote's window, rebuilt from the page (wiki: Screenshot plugin, decision 2: the browser route).
// The library (`modern-screenshot`; `html-to-image` failed the trial: it drew a
// scrolled panel from its top) clones the page into an SVG `foreignObject`, loads it as a `data:`
// image (the page's policy allows `img-src 'self' data: https:`, not `blob:`) and draws it on a canvas.
// Loaded on first use only. What the DOM does not hold (a frame from another origin) is blank. The
// widget's own veil and modal, marked `data-capture-skip` (SKIP_ATTRIBUTE), are left out.

import { captureScale, type Area, type Size } from "./area";
import { markStickyElements, pinStickyCopy } from "./sticky";

/** Marks what a capture leaves out: the capture's own veil and modal, drawn while it captures. */
export const SKIP_ATTRIBUTE = "data-capture-skip";

/** The colour behind what no element paints: the page's own, so a dark theme's text stays readable. */
function pageBackground(): string {
  const body = getComputedStyle(document.body).backgroundColor;
  return body === "rgba(0, 0, 0, 0)" || body === "transparent" ? getComputedStyle(document.documentElement).backgroundColor : body;
}

/** Whether the clone keeps `node`: all but what is marked to skip. */
function kept(node: Node): boolean {
  return !(node instanceof Element && node.hasAttribute(SKIP_ATTRIBUTE));
}

/**
 * The window as it shows now, at the screen's density (lowered under the pixel cap): a canvas of
 * the window's size times that scale. Throws with the library's reason when it fails.
 */
export async function captureWindow(): Promise<HTMLCanvasElement> {
  const view: Size = { width: window.innerWidth, height: window.innerHeight };
  const scale = captureScale(view, window.devicePixelRatio);
  const { domToCanvas } = await import("modern-screenshot");
  const unmark = markStickyElements(document.documentElement, kept);
  try {
    return await domToCanvas(document.documentElement, {
      width: view.width,
      height: view.height,
      scale,
      backgroundColor: pageBackground(),
      filter: kept,
      // The shell uses the system's fonts: nothing to embed, and looking reads every stylesheet.
      font: false,
      // Its default (100 ms) waits out an image bug of Safari and Firefox; WebView2 and Chrome have none.
      drawImageInterval: 0,
      // Off by default: a scrolled panel (a transcript at its end, a settings page) would show its top.
      features: { restoreScrollPosition: true },
      // Sticky bars would stick where the unscrolled copy has them: see sticky.ts.
      onCloneEachNode: pinStickyCopy,
    });
  } finally {
    unmark();
  }
}

/** `area` of `picture` (its own pixels) on a canvas of its own. */
export function cut(picture: HTMLCanvasElement, area: Area): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = area.width;
  canvas.height = area.height;
  const context = canvas.getContext("2d");
  if (context === null) throw new Error("no 2D canvas");
  context.drawImage(picture, area.x, area.y, area.width, area.height, 0, 0, area.width, area.height);
  return canvas;
}
