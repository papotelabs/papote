// The images a question card was answered with, on its settled line: small thumbnails, read-only,
// fetched through the cache of sent images (`attachment.get`). One the server no longer has is
// left out.

import type { AttachmentId } from "@bindings/AttachmentId";
import { For, Show, createResource } from "solid-js";
import { attachmentCache } from "../../state/attach";
import * as I from "../dock/imageLook";

function AnswerImage(props: { conversation: string; attachment: AttachmentId; n: number }) {
  const [src] = createResource(async () => {
    const l = await attachmentCache.get(props.conversation, props.attachment);
    return l.kind === "ready" ? l.src : null;
  });
  return (
    <Show when={src()}>
      {(s) => <img class={I.THUMB_IMG} src={s()} alt={`Image ${props.n}`} data-answer-image={props.attachment} />}
    </Show>
  );
}

/** A settled answer's images, in order, each a 64 px thumbnail. */
export function AnswerImages(props: { conversation: string; attachments: readonly AttachmentId[] }) {
  return (
    <Show when={props.attachments.length > 0}>
      <span class="flex flex-wrap gap-1" data-answer-images>
        <For each={props.attachments}>
          {(id, i) => (
            <span class={I.THUMB}>
              <AnswerImage conversation={props.conversation} attachment={id} n={i() + 1} />
            </span>
          )}
        </For>
      </span>
    </Show>
  );
}
