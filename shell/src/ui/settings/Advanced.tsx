// The collapsed "Advanced" section at the foot of a Settings page (the mockup's `.adv`): closed by
// default, its summary saying what is inside. With nothing inside it renders nothing, so a page
// whose advanced settings have no backend yet shows no empty section.

import { Show, children, type JSX } from "solid-js";
import { ADV, ADV_BODY, ADV_HINT, ADV_SEC, ADV_SUMMARY } from "./look";

/** Whether resolved children hold anything to draw; exported for tests. */
export function hasContent(nodes: readonly unknown[]): boolean {
  return nodes.some((n) => n !== null && n !== undefined && n !== false && n !== true && n !== "");
}

export function Advanced(props: {
  /** What is inside, beside the heading: "1 setting: own working folder by default". */
  hint: string;
  /** The page's id for it, so a link can open it. */
  id?: string;
  /** Open or closed, for a page that opens it from a link; left out, the person alone toggles it. */
  open?: boolean;
  /** Told when the person opens or closes it. */
  onToggle?: (open: boolean) => void;
  /** One `AdvancedSection` per group. */
  children?: JSX.Element;
}) {
  const resolved = children(() => props.children);
  return (
    <Show when={hasContent(resolved.toArray())}>
      <details
        class={ADV}
        id={props.id ?? "advanced"}
        open={props.open}
        onToggle={(e) => props.onToggle?.(e.currentTarget.open)}
      >
        <summary class={ADV_SUMMARY}>
          <h2>Advanced</h2>
          <span class={ADV_HINT}>{props.hint}</span>
        </summary>
        <div class={ADV_BODY}>{resolved()}</div>
      </details>
    </Show>
  );
}

/** A group of settings inside Advanced, under its own heading. */
export function AdvancedSection(props: { id: string; title: string; children: JSX.Element }) {
  return (
    <section class={ADV_SEC} aria-labelledby={`${props.id}-h`}>
      <h3 id={`${props.id}-h`}>{props.title}</h3>
      <div>{props.children}</div>
    </section>
  );
}
