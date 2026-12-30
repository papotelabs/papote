// What a Settings › Marketplace card (MarketplaceCard, MarketplaceRemoteCard) draws the same way:
// its head (logo, the name as the link a keyboard reaches, the publisher or the id, and a badge
// beside them) and a click on its body, which follows that link.

import type { PluginMark as Mark } from "@bindings/PluginMark";
import { Show, type JSX } from "solid-js";
import { mx } from "../../state/marketStrings";
import { followLink, isPlainClick, navigate } from "../../state/router";
import { MK_ID, MK_OPEN, MK_TOP } from "./marketLook";
import { PluginLogo } from "./PluginLogo";
import { ReviewedMark } from "./ReviewedMark";

/** A click on the card's body (not on a link, a control or selected text) opens `href`. */
export function cardClick(e: MouseEvent, href: string): void {
  if (!isPlainClick(e)) return;
  if (e.target instanceof Element && e.target.closest("a, button, input, select, textarea, dialog")) return;
  if ((window.getSelection()?.toString() ?? "") !== "") return;
  navigate(href);
}

/** The card's head; `children` is the badge at its end (the origin, or the source's). */
export function CardHead(props: {
  plugin: string;
  name: string;
  publisher: string | null | undefined;
  href: string;
  /** The name link's `data-action`. */
  action: string;
  logo: string | null | undefined;
  /** An image already read (a remote plugin's logo), instead of `logo`. */
  src?: string | null;
  icon: string | null | undefined;
  mark: Mark | null | undefined;
  /** The listing says Papote's team reviewed it: the "Reviewed by Papote" mark. */
  reviewed?: boolean;
  children: JSX.Element;
}) {
  return (
    <div class={MK_TOP}>
      <PluginLogo plugin={props.plugin} name={props.name} logo={props.logo} src={props.src} icon={props.icon} mark={props.mark} size="md" />
      <div class={MK_ID}>
        <b>
          <a class={MK_OPEN} href={props.href} data-action={props.action} onClick={(e) => { followLink(e, props.href); }}>
            {props.name}
          </a>
        </b>
        <span class="flex min-inline-0 flex-wrap items-center gap-x-2 gap-y-0.5">
          <Show when={props.publisher} fallback={<span class="truncate font-mono text-xs text-muted">{props.plugin}</span>}>
            {(p) => <span class="truncate text-xs text-muted" title={p()}>{mx("card.by", { publisher: p() })}</span>}
          </Show>
          <Show when={props.reviewed === true}><ReviewedMark /></Show>
        </span>
      </div>
      {props.children}
    </div>
  );
}
