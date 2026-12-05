// The composer at the foot of a conversation. The backend takes a message only on "your turn";
// the draft is kept per conversation while the panel shows another. The agent, provider, model and
// effort are not here: they are the header's agent chip (AgentChip). On the demo provider a strip
// above the box says no model is called (ProviderNotes). An ended conversation (ended by the
// person or by the agent's `papote.close`) takes no message: in the composer's place a line says
// so and offers Reopen (`conversation.setState` to `your-turn`). A done one takes messages as usual.
// Images come by Ctrl+V on the box, a drop on the composer or Attach; their thumbnails sit in the
// box above the text (DraftImageStrip), and Send waits while one uploads. Done and End sit beside
// Send, as the ⋯ menu's state items allow them (End is disabled, with why, while a turn runs).

import type { Conversation } from "@bindings/Conversation";
import { For, Show, createEffect, createSignal } from "solid-js";
import { stateOffers, type StateAction, type StateOffer } from "../../state/conversationMenu";
import { STATE_ITEM } from "./dockMenus";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf, sendMessage, setConversationState } from "../../state/client";
import { admitImages, attachmentCache, draftImages } from "../../state/attach";
import type { Source } from "../../state/draftImages";
import { cvt } from "../../state/conversationStrings";
import { draftOf, setDraft } from "../../state/drafts";
import { dropNote, takeComposerFocus } from "../../state/preparedNotes";
import { PreparedNote } from "./PreparedNote";
import { NextMessage } from "./NextMessage";
import { useAskerName } from "../cards/askerContext";
import { WORDS, dragHasFiles, pastedImages } from "../../state/images";
import { composerHeight, setComposerHeight } from "../../state/layout";
import { Button, Chip, Splitter, TextArea, pickFiles } from "../lib";
import { cx } from "../lib/native";
import { DraftImageStrip } from "./DraftImageStrip";
import * as I from "./imageLook";
import * as L from "./look";
import { DemoStrip } from "./ProviderNotes";
import { FORM_ERROR } from "../look";

/** Why an ended conversation takes no message (also `-32002` on send). */
const ENDED = "This conversation has ended. Reopen it to go on.";

/** The tooltips of the state buttons beside Send. */
const STATE_TITLE: Record<StateAction, string> = {
  done: "Mark this conversation done; a new message resumes it",
  ended: "End this conversation; it takes no message until reopened",
  reopen: "Reopen this conversation",
};

/** What the Attach picker offers; the first bytes decide afterwards. */
export const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";

/** `onBack`: back to the list, once Done or End beside Send has worked. */
export function Composer(props: { conversation: Conversation; onBack?: () => void }) {
  return (
    <Show when={props.conversation.state !== "ended"} fallback={<EndedFoot conversation={props.conversation} />}>
      <MessageForm conversation={props.conversation} onBack={props.onBack} />
    </Show>
  );
}

/** An ended conversation's foot (the mockup's #cv-fix foot): it says so, and Reopen. */
function EndedFoot(props: { conversation: Conversation }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const reopen = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await setConversationState(props.conversation.id, "your-turn");
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class={L.COMPOSER} data-composer="ended">
      <div class={L.ENDED_FOOT}>
        <output class={cx(L.HINT, "block")}>{ENDED}</output>
        <span class="flex-1" />
        <Button tone="primary" disabled={busy()} data-action="reopen" onPress={() => { void reopen(); }}>
          {busy() ? "Reopening…" : "Reopen"}
        </Button>
      </div>
      <Show when={error()}>{(m) => <p class={FORM_ERROR} role="alert">{m()}</p>}</Show>
    </div>
  );
}

function MessageForm(props: { conversation: Conversation; onBack?: (() => void) }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [dragging, setDragging] = createSignal(false);
  const asker = useAskerName();
  const id = () => props.conversation.id;
  const text = () => draftOf(id());
  const images = () => draftImages.imagesOf(id());
  let form: HTMLFormElement | undefined;
  // A prepared conversation opens with the focus here, cursor after its prefilled prompt.
  createEffect(() => {
    if (!takeComposerFocus(id())) return;
    const box = form?.querySelector("textarea");
    if (!box) return;
    box.focus();
    box.setSelectionRange(box.value.length, box.value.length);
  });
  const yourTurn = () => props.conversation.state === "your-turn";
  // A done conversation takes a message as on the person's turn: it resumes.
  const open = () => yourTurn() || props.conversation.state === "done";
  /** Why the attached images cannot go with the agent the conversation has now (it may have changed since). */
  const refused = (): string | null => {
    if (images().length === 0) return null;
    const a = admitImages(props.conversation);
    return a.ok ? null : a.reason;
  };
  // Text or at least one ready image; never while an image is still uploading or refused.
  const canSend = () =>
    open() &&
    !busy() &&
    refused() === null &&
    !draftImages.uploading(id()) &&
    (text().trim() !== "" || draftImages.ready(id()).length > 0);

  const attach = (blobs: readonly Blob[], source: Source) => {
    void draftImages.attach(id(), blobs, source, admitImages(props.conversation));
  };
  const pick = async () => {
    const admit = admitImages(props.conversation);
    if (!admit.ok) {
      draftImages.setNotice(id(), admit.reason);
      return;
    }
    attach(await pickFiles({ accept: IMAGE_TYPES, multiple: true }), "pick");
  };
  // dragenter and dragleave fire for each child crossed: a count says when the drag left the form.
  let depth = 0;
  const onDrag = (e: DragEvent, step: 1 | -1 | 0) => {
    if (!dragHasFiles(Array.from(e.dataTransfer?.types ?? []))) return;
    e.preventDefault();
    depth = Math.max(0, depth + step);
    setDragging(depth > 0);
  };

  const send = async () => {
    if (!canSend()) return;
    const conversation = id();
    const message = text();
    const sent = draftImages.ready(conversation);
    setBusy(true);
    setError(null);
    try {
      await sendMessage(conversation, message, sent.map((i) => i.attachment));
      // The message shows them at once, without asking the server for what the shell holds.
      for (const image of sent) if (image.src) attachmentCache.put(image.attachment, image.src);
      setDraft(conversation, "");
      dropNote(conversation);
      draftImages.clear(conversation);
    } catch (err) {
      // `-32002` is also "a turn is already running": the ended words only for "the conversation is ended".
      setError(err instanceof RpcFailure && err.code === codes.conflict && /is ended/.test(err.message) ? ENDED : messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  // Done and End beside Send, as the ⋯ menu allows them (Reopen is not needed: a done conversation takes a message).
  const [stateBusy, setStateBusy] = createSignal(false);
  const stateButtons = () => stateOffers(props.conversation.state).filter((o) => o.action !== "reopen");
  const setState = async (to: StateOffer["to"]) => {
    if (stateBusy()) return;
    setStateBusy(true);
    setError(null);
    try {
      await setConversationState(id(), to);
    } catch (err) {
      setError(messageOf(err));
      setStateBusy(false);
      return;
    }
    setStateBusy(false);
    // Done or ended, the conversation needs nothing more here: back to the list.
    props.onBack?.();
  };

  /** The suggested next message goes in the box, cursor at its end, to edit or send. */
  const take = (suggestion: string) => {
    setDraft(id(), suggestion);
    queueMicrotask(() => {
      const box = form?.querySelector("textarea");
      if (!box) return;
      box.focus();
      box.setSelectionRange(box.value.length, box.value.length);
    });
  };

  // The form's top line resizes the text box: dragged up it grows, kept per machine (state/layout.ts).
  const box = () => form?.querySelector("textarea") ?? null;
  const lineHeight = () => {
    const b = box();
    return (b && Number.parseFloat(getComputedStyle(b).lineHeight)) || 20;
  };
  const minHeight = () => 2 * lineHeight();
  const maxHeight = () => Math.max(minHeight(), Math.round(window.innerHeight * 0.6));
  const height = () => {
    const kept = composerHeight();
    if (kept === null) return box()?.offsetHeight ?? minHeight();
    return Math.min(maxHeight(), Math.max(minHeight(), kept));
  };

  const hint = () => {
    switch (props.conversation.state) {
      case "working":
        return "The Assistant is working; you can write, and send once it is your turn.";
      case "needs-you":
        return "Answer the card above to let the Assistant go on.";
      default:
        return null;
    }
  };

  return (
    <form
      ref={form}
      class={L.COMPOSER_FORM}
      data-dropping={dragging() ? "" : undefined}
      onSubmit={(e) => { e.preventDefault(); void send(); }}
      onDragEnter={(e) => { onDrag(e, 1); }}
      onDragOver={(e) => { onDrag(e, 0); }}
      onDragLeave={(e) => { onDrag(e, -1); }}
      onDrop={(e) => {
        if (!dragHasFiles(Array.from(e.dataTransfer?.types ?? []))) return;
        e.preventDefault();
        depth = 0;
        setDragging(false);
        attach(Array.from(e.dataTransfer?.files ?? []), "drop");
      }}
    >
      <Splitter
        class={L.COMPOSER_SPLITTER}
        orientation="horizontal"
        grows="after"
        label="Resize the message box"
        title="Drag to resize the message box · double-click to reset"
        data-action="resize-composer"
        value={height()}
        min={minHeight()}
        max={maxHeight()}
        step={lineHeight()}
        onMove={(v) => { setComposerHeight(Math.round(v)); }}
        onDblClick={() => { setComposerHeight(null); }}
      />
      <DemoStrip provider={props.conversation.provider} class={L.DEMO_IN_COMPOSER} />
      <PreparedNote conversation={props.conversation} />
      <NextMessage conversation={props.conversation} draft={text()} onTake={take} />
      <div
        class={cx(L.COMPOSER_BOX, dragging() && I.DROPPING)}
        style={composerHeight() === null ? undefined : { "--composer-h": `${height()}px` }}
      >
        <Show when={images().length > 0}>
          <DraftImageStrip images={images()} onRemove={(key) => { draftImages.remove(id(), key); }} />
        </Show>
        <TextArea
          onPaste={(e: ClipboardEvent) => {
            if (!e.clipboardData) return;
            const pasted = pastedImages(e.clipboardData);
            if (pasted.length === 0) return;
            e.preventDefault();
            attach(pasted, "paste");
          }}
          rows={2}
          aria-label="Message"
          id="composer-input"
          placeholder={open() ? cvt("composer.reply", { agent: asker() }) : "Write your next message…"}
          value={text()}
          onInput={(v) => { setDraft(id(), v); }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
        <div class={L.COMPOSER_TOOLS}>
          <Chip icon="paperclip" aria-label="Attach" title="Attach an image" data-action="attach" onPress={() => { void pick(); }} />
          <span class="flex-1" />
          <For each={stateButtons()}>
            {(offer) => (
              <Button
                emphasis="low"
                icon={STATE_ITEM[offer.action].icon}
                disabled={offer.why !== null || stateBusy()}
                title={offer.why ?? STATE_TITLE[offer.action]}
                data-action={`state-${offer.action}`}
                onPress={() => { void setState(offer.to); }}
              >
                {offer.action === "done" ? "Done" : "End"}
              </Button>
            )}
          </For>
          <Button tone="primary" type="submit" disabled={!canSend()} data-action="send">Send ↵</Button>
        </div>
      </div>
      <Show when={dragging()}><p class={I.DROP_HINT} aria-hidden="true">{WORDS.dropHint}</p></Show>
      <Show when={refused() ?? draftImages.noticeOf(id())}>{(m) => <p class={I.NOTICE} role="alert" data-image-notice>{m()}</p>}</Show>
      <Show when={error()}>{(m) => <p class={FORM_ERROR} role="alert">{m()}</p>}</Show>
      <Show when={hint()}>{(h) => <output class={cx(L.HINT, "block")}>{h()}</output>}</Show>
    </form>
  );
}
