// Settings' breadcrumb, one drawing for the whole frame: the category above a page's title
// (SettingsView), and the trail above a store page and the install views (StoreCrumbs,
// InstallPage). Each step is a link the shell follows in place; the last one is the page shown.
// A page with a place of its own inside it (the preset editor) lends the frame its end:
// `useSubPlace`, while that place is open.

import { For, createEffect, createSignal, onCleanup } from "solid-js";
import { followLink, isPlainClick } from "../../state/router";
import { CRUMBS, CRUMB_HERE, CRUMB_LINK, CRUMB_NEXT } from "./look";

/** A step of a breadcrumb before the page shown: its words and where it leads. */
export interface Crumb {
  label: string;
  href: string;
  /** Pressed: this instead of following `href` (a page's own way back, which may ask first). */
  onPress?: () => void;
  /** The link's `data-action`. */
  action?: string;
}

/** A place inside the page shown: its title, ending the frame's crumb, and the page's way back to itself. */
export interface SubPlace {
  here: string;
  back: () => void;
  /** The way back's `data-action`. */
  action: string;
}

const [subPlace, setSubPlace] = createSignal<SubPlace | null>(null);
/** The place the page shown is in, if any: the frame's crumb ends with it. */
export { subPlace };

/** Ends the frame's crumb with `place` while the calling component lives. */
export function useSubPlace(place: () => SubPlace): void {
  createEffect(() => { setSubPlace(place()); });
  onCleanup(() => { setSubPlace(null); });
}

export function SettingsCrumbs(props: {
  /** The trail's accessible name. */
  label: string;
  trail: readonly Crumb[];
  /** The page shown. */
  here: string;
  "data-part"?: string;
}) {
  const press = (e: MouseEvent, c: Crumb) => {
    if (c.onPress === undefined) followLink(e, c.href);
    // A modified click opens the link the browser's way, as on any other crumb; only a plain one is the page's.
    else if (isPlainClick(e)) { e.preventDefault(); c.onPress(); }
  };
  return (
    <nav aria-label={props.label} data-part={props["data-part"]}>
      <ol class={CRUMBS}>
        <For each={props.trail}>
          {(c, i) => (
            <li class={i() > 0 ? CRUMB_NEXT : undefined}>
              <a class={CRUMB_LINK} href={c.href} data-action={c.action} onClick={(e) => { press(e, c); }}>{c.label}</a>
            </li>
          )}
        </For>
        <li class={props.trail.length > 0 ? CRUMB_NEXT : undefined}>
          <span class={CRUMB_HERE} aria-current="page">{props.here}</span>
        </li>
      </ol>
    </nav>
  );
}
