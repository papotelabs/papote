// The level-one heading of a page whose content may draw none: a plugin's tab in the work area
// (PluginTabPage.tsx). Read by screen readers alone, it names what is shown, and steps aside
// (`hidden`) while the page around it holds a level-one heading of its own (a tab's `ui-heading`
// of level 1 or its Markdown's `#`, which play that part there: plugins/slotHeading.ts), so the
// page has one, never two. The shell draws it outside the view, which cannot remove it.

import { createSignal, onCleanup, onMount } from "solid-js";

/** Whether `root` holds a level-one heading other than the shell's own (`data-page-heading`). */
export function holdsOwnHeading(root: ParentNode): boolean {
  return root.querySelector("h1:not([data-page-heading])") !== null;
}

/** Whether a batch of changes added or removed an element (text that streams in changes no heading). */
function movedElements(records: readonly MutationRecord[]): boolean {
  const isElement = (n: Node) => n.nodeType === Node.ELEMENT_NODE;
  return records.some((r) => [...r.addedNodes].some(isElement) || [...r.removedNodes].some(isElement));
}

/** The heading, first in its page (`main`); its page is the element it is drawn in. */
export function PageHeading(props: { text: string }) {
  const [stepsAside, setStepsAside] = createSignal(false);
  let heading: HTMLHeadingElement | undefined;
  onMount(() => {
    const page = heading?.parentElement;
    if (!page) return;
    setStepsAside(holdsOwnHeading(page));
    const watch = new MutationObserver((records) => {
      if (movedElements(records)) setStepsAside(holdsOwnHeading(page));
    });
    watch.observe(page, { childList: true, subtree: true });
    onCleanup(() => { watch.disconnect(); });
  });
  return (
    <h1 ref={heading} class="sr-only" data-page-heading="" hidden={stepsAside()}>
      {props.text}
    </h1>
  );
}
