// An image shown larger, in a dialog of the shell: a thumbnail of the composer (where the person
// sees first what they are about to send) or an image of a sent message. Its title is the
// image's `alt`; Escape, the backdrop and Close shut it. The image can be zoomed, panned and fitted
// (ImageViewer.tsx's ImageInDialog).

import { Show } from "solid-js";
import { Dialog } from "../lib";
import { ImageInDialog } from "../lib/diagrams/ImageViewer";
import * as I from "./imageLook";

export function ImageDialog(props: { src: string | null; title: string; onClose: () => void }) {
  return (
    <Dialog open={props.src !== null} title={props.title} class={I.BIG_DIALOG} data-dialog="image" onClose={() => { props.onClose(); }}>
      <Show when={props.src}>{(src) => <ImageInDialog src={src()} label={props.title} />}</Show>
    </Dialog>
  );
}
