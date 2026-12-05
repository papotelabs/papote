// Where a drawing someone else made (a view's `ui-svg`, a render frame's diagram) is put in the
// page: in a shadow root of its own, on the viewer's stage (DiagramViewer.tsx). An inline SVG's
// `<style>` in an HTML document applies to the whole document; in a shadow root it applies to the
// drawing only, so a view's SVG cannot hide, cover or relabel the shell's buttons (wiki: Remote
// rendering, "A view cannot send CSS"). What it may still reach is its host (`:host`): the host
// sits in the stage, whose transform contains even a `position: fixed`, inside a box that clips.
//
// The root is open so the shell can find what a link rings inside a drawing (state/links.ts
// `ring`); views run in workers and never touch the page. Ids stay unique per drawing: a
// `url(#id)` resolves in the drawing's own tree.

/** The attribute that marks a drawing's host: `ring` looks into the shadow roots of these. */
export const DRAWING_HOST = "data-drawing-host";

/**
 * The shell's own rules inside each drawing's root: the page's style sheets do not reach in.
 * Laid out as the stage's `[&>svg]` classes do in the page, and a ringed target outlined as the
 * page's `[data-link-ring]` is.
 */
const ROOT_CSS =
  "svg{display:block;max-inline-size:none}" +
  "[data-link-ring]{outline:2px solid var(--accent);outline-offset:2px}";

/**
 * Puts `svg` in `host`'s shadow root (made the first time), with the shell's rules before it:
 * moved, not copied, so a drawing shown maximised leaves the column and comes back.
 */
export function drawInShadow(host: HTMLElement, svg: SVGSVGElement): ShadowRoot {
  host.setAttribute(DRAWING_HOST, "");
  const root = host.shadowRoot ?? host.attachShadow({ mode: "open" });
  const style = host.ownerDocument.createElement("style");
  style.textContent = ROOT_CSS;
  root.replaceChildren(style, svg);
  return root;
}

/** The first element under `root`, or inside a drawing under it, that `selector` finds. Throws on a bad selector. */
export function queryWithDrawings(root: ParentNode, selector: string): Element | null {
  const found = root.querySelector(selector);
  if (found) return found;
  for (const host of root.querySelectorAll(`[${DRAWING_HOST}]`)) {
    const inside = host.shadowRoot?.querySelector(selector);
    if (inside) return inside;
  }
  return null;
}
