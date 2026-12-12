// The composer's thumbnails, in a strip inside its box above the text: 64 px squares, each with a
// ✕ ("Remove image 1"); Delete or Backspace on a focused thumbnail removes it too, and a click
// opens it larger. Uploading shows a spinner; failed shows its reason on the tile. A right-click
// offers Open | Copy image | Remove (dockMenus.ts).

import { For, Match, Show, Switch, createSignal } from "solid-js";
import type { DraftImage } from "../../state/draftImages";
import { cvt } from "../../state/conversationStrings";
import { imageAlt } from "../../state/images";
import { Button, IconButton, Spinner } from "../lib";
import { ImageDialog } from "./ImageDialog";
import * as I from "./imageLook";
import { contextMenu } from "../lib/contextMenu";
import { imageEntries } from "./dockMenus";
import { copyImageAt } from "./menuCopies";

export function DraftImageStrip(props: { images: readonly DraftImage[]; onRemove: (key: string) => void }) {
  const [shown, setShown] = createSignal<{ src: string; title: string } | null>(null);
  let list: HTMLUListElement | undefined;
  // Focus goes on to the thumbnail now in its place, or the one before, else back to the message box.
  const remove = (key: string, index: number) => {
    props.onRemove(key);
    requestAnimationFrame(() => {
      const buttons = list?.isConnected ? Array.from(list.querySelectorAll<HTMLElement>("[data-draft-image] button")) : [];
      const thumbs = buttons.filter((b) => b.dataset.action !== "remove-image");
      (thumbs[Math.min(index, thumbs.length - 1)] ?? document.getElementById("composer-input"))?.focus();
    });
  };
  const altOf = (image: DraftImage, index: number) =>
    image.mime && image.width > 0 ? imageAlt(index, props.images.length, image.width, image.height, image.mime) : `Image ${index + 1} of ${props.images.length}`;
  return (
    <>
      <ul ref={list} class={I.STRIP} aria-label="Attached images" data-draft-images>
        <For each={props.images}>
          {(image, i) => (
            <li
              ref={(el) => {
                contextMenu(el, () => {
                  const src = image.src;
                  return imageEntries({
                    open: src ? () => { setShown({ src, title: altOf(image, i()) }); } : null,
                    copy: src ? () => { void copyImageAt(src); } : null,
                    remove: () => { remove(image.key, i()); },
                  });
                });
              }}
              class={I.THUMB}
              data-draft-image={image.key} data-state={image.state}>
              <Switch>
                <Match when={image.state === "failed"}>
                  <div class={I.THUMB_FAILED} role="img" aria-label={`${altOf(image, i())}: ${image.error ?? ""}`} title={image.error ?? undefined}>
                    {image.error}
                  </div>
                </Match>
                <Match when={image.src}>
                  {(src) => (
                    <Button
                      class={I.THUMB_BUTTON}
                      emphasis="low"
                      label={altOf(image, i())}
                      onPress={() => { setShown({ src: src(), title: altOf(image, i()) }); }}
                      onKeyDown={(e) => {
                        if (e.key === "Delete" || e.key === "Backspace") {
                          e.preventDefault();
                          remove(image.key, i());
                        }
                      }}
                    >
                      <img class={I.THUMB_IMG} src={src()} alt="" />
                    </Button>
                  )}
                </Match>
                <Match when={true}>
                  <div class={I.THUMB_PENDING} />
                </Match>
              </Switch>
              <Show when={image.state === "uploading"}>
                {/* The spinner for the eye; its state in words for a screen reader, one per tile. */}
                <span class={I.THUMB_BUSY} aria-hidden="true"><Spinner /></span>
                <output class="sr-only" data-uploading>{cvt("image.uploading", { n: String(i() + 1) })}</output>
              </Show>
              <IconButton
                class={I.THUMB_REMOVE}
                icon="x"
                size="small"
                label={cvt("image.remove", { n: String(i() + 1) })}
                data-action="remove-image"
                onPress={() => { remove(image.key, i()); }}
              />
            </li>
          )}
        </For>
      </ul>
      <ImageDialog src={shown()?.src ?? null} title={shown()?.title ?? ""} onClose={() => setShown(null)} />
    </>
  );
}
