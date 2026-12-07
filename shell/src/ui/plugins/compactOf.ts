// Whether the view's frame is at the `compact` size class (under 48rem wide): what `collapse` on a
// `ui-tabs` or a `ui-segmented` follows, so a view never sends pixels. It reads the class from the
// view's root as the view's own `init` does (viewSize.ts), and tells again when it crosses.

import { createEffect, createSignal, onCleanup, type Accessor } from "solid-js";
import { observeSizeClass } from "./viewSize";

/** True while the view's root (`root()`, reactive) is compact. Call in a component. */
export function createCompact(root: () => HTMLElement | undefined): Accessor<boolean> {
  const [compact, setCompact] = createSignal(false);
  createEffect(() => {
    const el = root();
    if (!el) return;
    onCleanup(observeSizeClass(el, (size) => { setCompact(size === "compact"); }));
  });
  return compact;
}
