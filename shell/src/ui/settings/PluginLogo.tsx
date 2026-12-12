// A plugin's tile: the image its manifest declares as `logo`, through `plugin.asset` as a `data:` URL
// in an `<img>` (an SVG never inline); else (while it loads, none declared, or it fails) the `mark` it
// declares, flat tangram pieces as an inline SVG on its colouring's tile (brand/PluginMark.tsx; round
// for the `xs` chip, else the mockup's 28 % rounded square); else the `icon` it declares as a Lucide
// icon, else the puzzle. Never a letter. The order is pluginLook.ts's `tileKindOf`.

import type { PluginMark as Mark } from "@bindings/PluginMark";
import { Match, Switch, createEffect, createSignal, on } from "solid-js";
import { usePluginAsset } from "../../state/pluginDetails";
import { AVATAR_PAINT } from "../brand/avatarLook";
import { PluginMark } from "../brand/PluginMark";
import { tileKindOf } from "../brand/pluginLook";
import { LucideIcon } from "../lib/Icon";
import { pluginIconName } from "../lib/pluginIcons";
import { SICO_STROKE } from "../lib/look";
import { cx } from "../lib/native";

/** By where it shows: a text-xs chip (`xs`), the add-plugin card (`sm`), a Marketplace card (`md`), a store page's head (`lg`, smaller on a compact page). */
const LOGO_SIZE = {
  xs: "inline-[1.15rem] block-[1.15rem] text-[0.65rem] leading-none",
  sm: "inline-[1.6rem] block-[1.6rem] text-[0.85rem]",
  md: "inline-[2.5rem] block-[2.5rem] text-[1.15rem]",
  lg: cx(
    "inline-[4.5rem] block-[4.5rem] text-[2.2rem]",
    "@max-regular/page:inline-[3.5rem] @max-regular/page:block-[3.5rem] @max-regular/page:text-[1.7rem]",
  ),
} as const;
/** The corners of an image or icon tile. */
const LOGO_ROUND = {
  xs: "rounded-full",
  sm: "rounded-[0.45rem]",
  md: "rounded-[0.6rem]",
  lg: "rounded-[1.1rem] @max-regular/page:rounded-[0.9rem]",
} as const;
/** The corners of a mark's tile: the mockup's 28 %, the round chip staying round. */
const MARK_ROUND = { xs: "rounded-full", sm: "rounded-[28%]", md: "rounded-[28%]", lg: "rounded-[28%]" } as const;
const LOGO = "inline-grid flex-none place-items-center border font-bold";
/** A mark on its colouring's tile (avatarLook.ts's AVATAR_PAINT sets the colours). */
const LOGO_MARK = "overflow-hidden border-transparent bg-(--av-tile) p-0 [&>svg]:block [&>svg]:inline-full [&>svg]:block-full";
/** The icon on the plugin colour, or the image on the surface. */
const LOGO_ICON = "border-transparent bg-plug-fill text-white";
const LOGO_IMG = "overflow-hidden border-border bg-surface p-0 [&>img]:block [&>img]:inline-full [&>img]:block-full [&>img]:object-contain";

/**
 * `src`: the image already read, as a `data:` URL (a package not installed yet, whose logo
 * `plugin.installPlan` answers inline: `plugin.asset` serves only plugins found); null: no image.
 * Without an image (none declared, still loading, or failed) the tile draws the plugin's `mark` when
 * it has one, else its `icon`, else the puzzle: never a letter. The tile is decorative (the name is
 * written beside it); `name` is its tooltip.
 */
export function PluginLogo(props: {
  plugin: string;
  name: string;
  logo: string | null | undefined;
  size: keyof typeof LOGO_SIZE;
  src?: string | null;
  icon?: string | null;
  mark?: Mark | null;
}) {
  const asset = usePluginAsset(() => props.plugin, () => (props.src === undefined ? props.logo : null));
  // An image the browser could not decode falls back to the mark or the icon too.
  const [broken, setBroken] = createSignal(false);
  // Another image (a new logo shipped, or another plugin shown) gets its own try.
  createEffect(on([() => props.plugin, () => props.src, () => props.logo], () => { setBroken(false); }, { defer: true }));
  const url = () => {
    if (broken()) return null;
    if (props.src !== undefined) return props.src;
    const a = asset();
    return a.status === "ready" ? a.url : null;
  };
  const kind = () => tileKindOf(url() !== null, props.mark);
  const cls = () => {
    const k = kind();
    if (k === "image") return cx(LOGO, LOGO_SIZE[props.size], LOGO_ROUND[props.size], LOGO_IMG);
    const m = props.mark;
    if (k === "mark" && m) return cx(LOGO, LOGO_SIZE[props.size], MARK_ROUND[props.size], LOGO_MARK, AVATAR_PAINT[m.colouring]);
    return cx(LOGO, LOGO_SIZE[props.size], LOGO_ROUND[props.size], LOGO_ICON);
  };
  return (
    <span class={cls()} aria-hidden="true" title={props.name} data-logo={kind()}>
      <Switch fallback={<LucideIcon name={pluginIconName(props.icon)} class={cx(SICO_STROKE, "inline-[1.3em] block-[1.3em]")} />}>
        <Match when={kind() === "image" ? url() : null}>
          {(src) => <img src={src()} alt="" decoding="async" onError={() => setBroken(true)} />}
        </Match>
        <Match when={kind() === "mark" ? props.mark : null}>{(m) => <PluginMark pieces={m().pieces} />}</Match>
      </Switch>
    </span>
  );
}
