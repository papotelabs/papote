// The way back above a store page and an install view (mockups marketplace-plugin and
// marketplace-install-source, `.mp-nav`): a back link, then the breadcrumb Settings › Marketplace
// (› This workspace's plugins) › the page (SettingsCrumbs). The back arrow is an icon, mirrored
// right to left.

import type { JSX } from "solid-js";
import { followLink, settingsHref } from "../../state/router";
import { DEFAULT_PAGE } from "../../state/settingsCategories";
import { TOOL_LINK } from "../dock/look";
import { Glyph } from "../lib";
import { SettingsCrumbs, type Crumb } from "./SettingsCrumbs";
import { mp } from "./storeStrings";
import { MP_BACK_ICON, MP_NAV } from "./storeLook";

export type { Crumb } from "./SettingsCrumbs";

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
  const trail = () => [{ label: mp("crumbs.settings"), href: settingsHref(DEFAULT_PAGE, props.workspace) }, ...props.trail];
  return (
    <div class={MP_NAV} ref={(el) => { props.ref?.(el); }}>
      <a class={TOOL_LINK} href={props.back.href} data-action="back-to-marketplace" onClick={(e) => { followLink(e, props.back.href); }}>
        <Glyph name="chevron-left" class={MP_BACK_ICON} />{props.back.label}
      </a>
      <SettingsCrumbs label={mp("crumbs.label")} trail={trail()} here={props.here} />
    </div>
  );
}
