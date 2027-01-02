// A sent message's images, drawn before its text in the order of its blocks. Each is a thumbnail
// within 240×180 CSS px; its bytes come from `attachment.get` (through the cache) once it scrolls
// into view, and meanwhile a box of its proportions stands in. A click opens it larger; an image
// the server no longer has says "Image unavailable" in the same box. A right-click offers Open |
// Copy image (dockMenus.ts).

import type { Block } from "@bindings/Block";
import { For, Match, Switch, createSignal, onCleanup, onMount } from "solid-js";
import { attachmentCache } from "../../state/attach";
import type { Loaded } from "../../state/attachmentCache";
import { WORDS, boxWithin, imageAlt } from "../../state/images";
import { Button } from "../lib";
import { ImageDialog } from "./ImageDialog";
import * as I from "./imageLook";
import { contextMenu } from "../lib/contextMenu";
import { imageEntries } from "./dockMenus";
import { copyImageAt } from "./menuCopies";

type ImageBlock = Extract<Block, { type: "image" }>;

export function MessageImages(props: { conversation: string; blocks: readonly Block[] }) {
  const images = () => props.blocks.filter((b): b is ImageBlock => b.type === "image");
  const [shown, setShown] = createSignal<{ src: string; title: string; keep: string } | null>(null);
  return (
    <div class={I.MSG_IMAGES} data-message-images>
      <For each={images()}>
        {(block, i) => (
          <MessageImage
            conversation={props.conversation}
            block={block}
            alt={imageAlt(i(), images().length, block.width, block.height, block.mime)}
            onOpen={(src, title) => setShown({ src, title, keep: `img:${block.attachment}` })}
          />
        )}
      </For>
      <ImageDialog src={shown()?.src ?? null} title={shown()?.title ?? ""} onClose={() => setShown(null)} conversation={props.conversation} keep={shown()?.keep} />
    </div>
  );
}

function MessageImage(props: { conversation: string; block: ImageBlock; alt: string; onOpen: (src: string, title: string) => void }) {
  const [loaded, setLoaded] = createSignal<Loaded | null>(null);
  const readySrc = () => { const l = loaded(); return l?.kind === "ready" ? l.src : null; };
  const box = () => boxWithin(props.block.width, props.block.height);
  const size = () => ({ "inline-size": `${box().width}px`, "block-size": `${box().height}px` });
  let el: HTMLDivElement | undefined;

  onMount(() => {
    if (!el) return;
    let live = true;
    const load = () => {
      void attachmentCache.get(props.conversation, props.block.attachment).then((r) => { if (live) setLoaded(r); });
    };
    if (typeof IntersectionObserver === "undefined") {
      load();
    } else {
      const seen = new IntersectionObserver((entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          seen.disconnect();
          load();
        }
      }, { rootMargin: "200px" });
      seen.observe(el);
      onCleanup(() => { seen.disconnect(); });
    }
    onCleanup(() => { live = false; });
  });

  return (
    <div
      ref={(div) => {
        el = div;
        contextMenu(div, () => {
          const src = readySrc();
          return imageEntries({
            open: src === null ? null : () => { props.onOpen(src, props.alt); },
            copy: src === null ? null : () => { void copyImageAt(src); },
          });
        });
      }}
      class={I.MSG_IMAGE_SLOT} style={size()} data-image={props.block.attachment}>
      <Switch>
        <Match when={readySrc()}>
          {(src) => (
            <Button class={I.MSG_IMAGE} emphasis="low" label={props.alt} onPress={() => { props.onOpen(src(), props.alt); }}>
              <img class={I.MSG_IMAGE_IMG} src={src()} alt="" />
            </Button>
          )}
        </Match>
        <Match when={loaded() !== null}>
          <div class={I.MSG_IMAGE_BOX} role="img" aria-label={`${props.alt}: ${WORDS.unavailable}`} data-unavailable>
            {WORDS.unavailable}
          </div>
        </Match>
        <Match when={true}>
          <div class={I.MSG_IMAGE_BOX} role="img" aria-label={props.alt} aria-busy="true" data-loading />
        </Match>
      </Switch>
    </div>
  );
}
