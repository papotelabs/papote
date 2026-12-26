// The images of a Markdown text (MarkdownTree.tsx), as state/markdown.ts's policy lets them show:
// - `MdPicture`: a placeholder with the alt text, for an image that is never loaded, one being
//   fetched and one that could not be shown;
// - `MdShownImage`: the `<img>` itself, never wider than its line (MD_IMAGE), its alt text kept,
//   sent without a referrer; a broken one calls `onBroken`, and its owner draws the placeholder;
// - `MdWebImage`: an `https:` image. A remote image tells its host who reads, so it is a button
//   showing the alt text and the host until the person clicks it; then that address is loaded,
//   here and wherever it is drawn again until the window closes.
// A file of the workspace is MarkdownFileImage.tsx's, which fetches it.

import { Match, Switch, createSignal } from "solid-js";
import type { MdImageSize } from "../../state/markdownNodes";
import { Glyph } from "./Icon";
import { MD_IMAGE, MD_PICTURE_HOST, MD_PICTURE_LOAD } from "./markdownLook";
import { mdt } from "./markdownStrings";
import { cx } from "./native";

/** Why a placeholder shows: `hidden` (never loaded), `loading`, `failed`. */
export type PictureWhy = "hidden" | "loading" | "failed";

const WHY = { hidden: "picture.hidden", loading: "picture.loading", failed: "picture.failed" } as const;

/** `class`: the placeholder's look (MdLook's `picture`). */
export function MdPicture(props: { class: string; alt: string; why?: PictureWhy; ref?: (el: HTMLSpanElement) => void }) {
  const why = () => props.why ?? "hidden";
  return (
    <span
      ref={props.ref}
      class={props.class}
      role="img"
      aria-label={props.alt || mdt("picture")}
      aria-busy={why() === "loading" ? "true" : undefined}
      title={mdt(WHY[why()])}
      data-md-picture={why()}
    >
      <Glyph name="image" />
      {props.alt || mdt("picture")}
    </span>
  );
}

/**
 * `width`, `height`: the size a document's `<img>` asked for, in CSS pixels (state/markdownNodes.ts's
 * cap). A width keeps the image's proportions and never passes the line (MD_IMAGE); a height
 * alone is set as a style, since MD_IMAGE's automatic height would drop the attribute.
 */
export function MdShownImage(props: { src: string; alt: string; onBroken: () => void } & MdImageSize) {
  return (
    <img
      class={MD_IMAGE}
      src={props.src}
      alt={props.alt}
      width={props.width}
      height={props.height}
      style={props.width === undefined && props.height !== undefined ? { "block-size": `${props.height}px` } : undefined}
      decoding="async"
      referrerpolicy="no-referrer"
      data-md-image=""
      onError={() => { props.onBroken(); }}
    />
  );
}

/** The web addresses the person asked to load, until the window closes. */
const asked = new Set<string>();
/** Most addresses remembered; past it, all are forgotten and ask again. */
const MAX_ASKED = 500;

/** Forgets every web image the person asked to load (tests). */
export function forgetWebImages(): void {
  asked.clear();
}

/** `src`: an `https:` address the policy parsed; `host`: its host; `class`: the placeholder's look; `width`, `height`: the size of the image once loaded. */
export function MdWebImage(props: { class: string; src: string; host: string; alt: string } & MdImageSize) {
  const [clicked, setClicked] = createSignal(false);
  const [broken, setBroken] = createSignal(false);
  const shown = () => clicked() || asked.has(props.src);
  const load = () => {
    if (asked.size >= MAX_ASKED) asked.clear();
    asked.add(props.src);
    setClicked(true);
  };
  return (
    <Switch>
      <Match when={broken()}><MdPicture class={props.class} alt={props.alt} why="failed" /></Match>
      <Match when={shown()}><MdShownImage src={props.src} alt={props.alt} width={props.width} height={props.height} onBroken={() => setBroken(true)} /></Match>
      <Match when={true}>
        <button
          type="button"
          class={cx(props.class, MD_PICTURE_LOAD)}
          aria-label={props.alt ? mdt("picture.load", { alt: props.alt, host: props.host }) : mdt("picture.loadUnnamed", { host: props.host })}
          title={mdt("picture.web", { host: props.host })}
          data-md-picture="web"
          onClick={load}
        >
          <Glyph name="image" />
          <span>{props.alt || mdt("picture")}</span>
          <span class={MD_PICTURE_HOST}>{props.host}</span>
        </button>
      </Match>
    </Switch>
  );
}
