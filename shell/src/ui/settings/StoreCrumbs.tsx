// The way back above a store page and an install view (mockups marketplace-plugin and
// marketplace-install-source, `.mp-nav`): a back link, then the breadcrumb Settings › Marketplace
// (› This workspace's plugins) › the page. The back arrow is an icon, mirrored right to left.

import { For, type JSX } from "solid-js";
import { followLink, settingsHref } from "../../state/router";
import { DEFAULT_CATEGORY } from "../../state/settingsCategories";
import { TOOL_LINK } from "../dock/look";
import { Glyph } from "../lib";
import { mp } from "./storeStrings";
import { MP_BACK_ICON, MP_CRUMB_HERE, MP_CRUMB_LINK, MP_CRUMB_NEXT, MP_CRUMBS, MP_NAV } from "./storeLook";

/** A step of the breadcrumb between Settings and the page. */
export interface Crumb {
  label: string;
  href: string;
}

export function StoreCrumbs(props: {
  workspace: string;
  /** Where the back link leads, and its words. */
  back: Crumb;
  /** The steps after Settings, the Marketplace first. */
  trail: readonly Crumb[];
  /** The page itself. */
  here: string;
  ref?: (el: HTMLDivElement) => void;
}): JSX.Element {
  const settings = () => settingsHref(DEFAULT_CATEGORY, props.workspace);
  return (
    <div class={MP_NAV} ref={(el) => { props.ref?.(el); }}>
      <a class={TOOL_LINK} href={props.back.href} data-action="back-to-marketplace" onClick={(e) => { followLink(e, props.back.href); }}>
        <Glyph name="chevron-left" class={MP_BACK_ICON} />{props.back.label}
      </a>
      <nav aria-label={mp("crumbs.label")}>
        <ol class={MP_CRUMBS}>
          <li><a class={MP_CRUMB_LINK} href={settings()} onClick={(e) => { followLink(e, settings()); }}>{mp("crumbs.settings")}</a></li>
          <For each={props.trail}>
            {(c) => <li class={MP_CRUMB_NEXT}><a class={MP_CRUMB_LINK} href={c.href} onClick={(e) => { followLink(e, c.href); }}>{c.label}</a></li>}
          </For>
          <li class={MP_CRUMB_NEXT}><span class={MP_CRUMB_HERE} aria-current="page">{props.here}</span></li>
        </ol>
      </nav>
    </div>
  );
}
