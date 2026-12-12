// The shared `anchor` prop of every `ui-*` component (wiki: Show links, "Plugin tabs"), written
// once where a node becomes an element rather than by each part: the first element the part
// draws (its root, a rich widget's or a frame's host) is marked `data-anchor="<plugin>.<anchor>"`
// while the node carries one. An overlay drawn in a portal has no element here and is not marked.

import { children, createRenderEffect, type JSX } from "solid-js";

/** `children`, its first element marked with `anchor` (remoteCtx.ts's anchorOf) while there is one. */
export function NodeAnchor(props: { anchor: string | undefined; children: JSX.Element }) {
  const drawn = children(() => props.children);
  let marked: HTMLElement | SVGElement | undefined;
  createRenderEffect(() => {
    const anchor = props.anchor;
    // The common case, a node that never had an anchor, reads nothing more.
    if (anchor === undefined && marked === undefined) return;
    const el = drawn.toArray().find((n): n is HTMLElement | SVGElement => n instanceof HTMLElement || n instanceof SVGElement);
    if (marked !== undefined && (marked !== el || anchor === undefined)) delete marked.dataset.anchor;
    marked = undefined;
    if (el !== undefined && anchor !== undefined) {
      el.dataset.anchor = anchor;
      marked = el;
    }
  });
  return <>{drawn()}</>;
}
