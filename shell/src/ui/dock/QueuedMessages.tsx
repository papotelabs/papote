// The person's queued messages (state/queued.ts), drawn after the turn's content: sent while a
// turn ran or waited on a card, each waits as the person's bubble with "Queued" and Cancel under
// it until the agent reads it, when it leaves for its read copy at its place in the timeline.
// Cancel takes it back into the composer, text, images and files. Left on the person's turn (a restart
// cut their turn), they say "Not sent" and offer Send, which starts a turn from them.

import type { Conversation } from "@bindings/Conversation";
import type { Message } from "@bindings/Message";
import { For, Show, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { attachmentCache, draftFiles, draftImages } from "../../state/attach";
import { messageOf, sendQueuedMessages, unqueueMessage } from "../../state/client";
import { cvt } from "../../state/conversationStrings";
import { draftOf, setDraft } from "../../state/drafts";
import { leftWaiting, takeBack, unqueueErrorText, type TakeBackPorts } from "../../state/queued";
import { Button } from "../lib";
import { FORM_ERROR } from "../look";
import { MessageFiles } from "./MessageFiles";
import { MessageImages } from "./MessageImages";
import * as L from "./look";

const ports: TakeBackPorts = {
  unqueue: unqueueMessage,
  draftOf,
  setDraft,
  restoreImages: (conversation, images) => draftImages.restore(conversation, images),
  restoreFiles: (conversation, files) => { draftFiles.restore(conversation, files); },
  imageSrc: async (conversation, attachment) => {
    const loaded = await attachmentCache.get(conversation, attachment);
    return loaded.kind === "ready" ? loaded.src : null;
  },
  showImage: (conversation, key, src) => { draftImages.showImage(conversation, key, src); },
};

/** `queued`: the conversation's queued messages, oldest first; `agent`: its agent's name. */
export function QueuedMessages(props: { conversation: Conversation; queued: readonly Message[]; agent: string }) {
  /** The message being cancelled, or `send` while Send goes. */
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const left = () => leftWaiting(props.conversation.state, props.queued);

  const cancel = async (m: Message) => {
    if (busy() !== null) return;
    setBusy(m.id);
    setError(null);
    try {
      await takeBack(m, ports);
      document.getElementById("composer-input")?.focus();
    } catch (err) {
      setError(unqueueErrorText(err, props.agent, messageOf));
    } finally {
      setBusy(null);
    }
  };

  const send = async () => {
    if (busy() !== null) return;
    setBusy("send");
    setError(null);
    try {
      await sendQueuedMessages(props.conversation.id);
    } catch (err) {
      setError(cvt("queued.sendFailed", { message: messageOf(err) }));
    } finally {
      setBusy(null);
    }
  };

  return (
    <Show when={props.queued.length > 0 || error() !== null}>
      <section class={L.QUEUED} aria-label={cvt("queued.list")} data-queued-messages={left() ? "left" : "queued"}>
        <Show when={left()}>
          <p class={L.QUEUED_NOTE}>{cvt("queued.leftNote")}</p>
        </Show>
        <For each={props.queued}>
          {(m) => (
            <div class={L.QUEUED_ITEM} data-queued={m.id}>
              <div class={L.QUEUED_BUBBLE} id={m.id} data-message={m.id} data-role="user" data-status="queued">
                <Show when={m.blocks.some((b) => b.type === "image")}>
                  <MessageImages conversation={m.conversationId} blocks={m.blocks} />
                </Show>
                <Show when={m.blocks.some((b) => b.type === "file")}>
                  <MessageFiles blocks={m.blocks} />
                </Show>
                <For each={m.blocks}>
                  {(block) => (
                    <Show when={block.type === "text" && block.text !== "" && block}>
                      {(b) => <p class={L.MSG_TEXT} data-message-text="">{b().text}</p>}
                    </Show>
                  )}
                </For>
              </div>
              <div class={L.QUEUED_TOOLS}>
                <span class={L.QUEUED_LABEL}>{left() ? cvt("queued.leftLabel") : cvt("queued.label")}</span>
                <Button
                  size="small"
                  emphasis="low"
                  title={cvt("queued.cancelTitle")}
                  disabled={busy() !== null}
                  aria-busy={busy() === m.id}
                  data-action="unqueue"
                  onPress={() => { void cancel(m); }}
                >
                  {cvt("queued.cancel")}
                </Button>
              </div>
            </div>
          )}
        </For>
        <Show when={left()}>
          <Button
            tone="primary"
            size="small"
            title={cvt("queued.sendTitle")}
            disabled={busy() !== null}
            aria-busy={busy() === "send"}
            data-action="send-queued"
            onPress={() => { void send(); }}
          >
            {cvt("queued.send")}
          </Button>
        </Show>
        <Show when={error()}>{(text) => <><p class={FORM_ERROR} role="alert" data-queued-error>{text()}</p><InvestigateError surface="conversation-panel" area="Queued messages" message={text()} /></>}</Show>
      </section>
    </Show>
  );
}
