// The composer at the foot of a conversation. On "your turn" a message starts a turn; while a turn
// runs or waits on a card it is queued in it (state/queued.ts, drawn by QueuedMessages), and ■ Stop
// stays in the header. The draft is kept per conversation while the panel shows another. The agent, provider, model and
// effort are not here: they are the header's agent chip (AgentChip). On the demo provider a strip
// above the box says no model is called (ProviderNotes). An ended conversation (ended by the
// person or by the agent's `papote.close`) takes no message: in the composer's place a line says
// so and offers Reopen (`conversation.setState` to `your-turn`). A done one takes messages as usual.
// Images and other files come by Ctrl+V on the box, a drop on the composer or Attach; the images'
// thumbnails (DraftImageStrip) and the other files' chips (DraftFileStrip) sit in the box above the
// text, and Send waits while one uploads. Done and End sit beside
// Send, as the ⋯ menu's state items allow them (End is disabled, with why, while a turn runs); for
// a conversation whose folder's plugin declares end actions, End offers those (ComposerEnd.tsx).

import type { Conversation } from "@bindings/Conversation";
import { For, Show, createEffect, createSignal } from "solid-js";
import { conflictReason } from "../../api/errorData";
import { conversationOffers, type MenuPlace, type StateAction, type StateOffer } from "../../state/conversationMenu";
import { useEndActionState } from "../../state/conversationEnd";
import { ComposerEnd } from "./ComposerEnd";
import { STATE_ITEM } from "./dockMenus";
import { messageOf, sendMessage, setConversationState } from "../../state/client";
import { admitFiles, admitImages, attachmentCache, draftFiles, draftImages } from "../../state/attach";
import { sortAttachments } from "../../state/attachSort";
import type { Source } from "../../state/draftImages";
import { fwt } from "../../state/fileStrings";
import { compacting } from "../../state/conversationCompact";
import { setStateWithUndo } from "../../state/conversationStateUndo";
import { cvt } from "../../state/conversationStrings";
import { draftAfterSend, draftOf, setDraft } from "../../state/drafts";
import { sendMode } from "../../state/queued";
import { dropNote, takeComposerFocus } from "../../state/preparedNotes";
import { PreparedNote } from "./PreparedNote";
import { NextMessage } from "./NextMessage";
import { ProposedNote } from "./ProposedNote";
import { useAskerName } from "../cards/askerContext";
import { composerHeight, setComposerHeight } from "../../state/layout";
import { Button, Chip, Splitter, TextArea, pickFiles } from "../lib";
import { cx } from "../lib/native";
import { clearOfToasts } from "../frame/toastFloor";
import { DraftFileStrip } from "./DraftFileStrip";
import { DraftImageStrip } from "./DraftImageStrip";
import { createImageDrop } from "./imageDrop";
import * as I from "./imageLook";
import * as L from "./look";
import { DemoStrip, UnusableStrip } from "./ProviderNotes";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";

/** Why an ended conversation takes no message: its foot says so. */
const ENDED = "This conversation has ended. Reopen it to go on.";

/** The box grows with its text up to this share of the window's height, unless its splitter was dragged. */
const GROW = 0.4;

/** The tooltips of the state buttons beside Send. */
const STATE_TITLE: Record<StateAction, string> = {
  done: "Mark this conversation done; a new message resumes it",
  ended: "End this conversation; it takes no message until reopened",
  reopen: "Reopen this conversation",
};

/** End's tooltip while the ways to end its folder are still being read. */
const END_LOADING = "Reading how this conversation's folder can end…";

/** Where the state buttons stand, for conversationOffers: only its states and end actions are read here. */
const COMPOSER_PLACE: MenuPlace = { frame: null, full: true };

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
    <div ref={clearOfToasts} class={L.COMPOSER} data-composer="ended">
      <div class={L.ENDED_FOOT}>
        <output class={cx(L.HINT, "block")}>{ENDED}</output>
        <span class="flex-1" />
        <Button tone="primary" disabled={busy()} data-action="reopen" onPress={() => { void reopen(); }}>
          {busy() ? "Reopening…" : "Reopen"}
        </Button>
      </div>
      <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="Composer: reopen" message={m()} details={{ Conversation: props.conversation.id }} /></>}</Show>
    </div>
  );
}

function MessageForm(props: { conversation: Conversation; onBack?: (() => void) }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const asker = useAskerName();
  const id = () => props.conversation.id;
  const text = () => draftOf(id());
  const images = () => draftImages.imagesOf(id());
  const files = () => draftFiles.filesOf(id());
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
  /** Send starts a turn on the person's turn, and queues the message while a turn runs or waits on a card. */
  const mode = () => sendMode(props.conversation.state);
  /** A compaction holds the conversation: the server refuses a message, Done and End as busy until it ends. In a conversation's pane the whole form is inert meanwhile (CompactingVeil.tsx). */
  const held = () => compacting(id());
  const sendTitle = () => {
    if (held()) return cvt("composer.compactingTitle");
    if (uploading()) return fwt("send.waiting");
    return mode() === "queue" ? cvt("composer.queueTitle", { agent: asker() }) : undefined;
  };
  /** An image or a file still uploading: Send waits for it. */
  const uploading = () => sorting() > 0 || draftImages.uploading(id()) || draftFiles.uploading(id());
  /** Attachments whose first bytes are still being read to tell images from files: they have no chip yet. */
  const [sorting, setSorting] = createSignal(0);
  // Text or at least one ready image or file; never while one is still uploading or an image is refused.
  const canSend = () =>
    mode() !== null &&
    !busy() &&
    !held() &&
    refused() === null &&
    !uploading() &&
    (text().trim() !== "" || draftImages.ready(id()).length > 0 || draftFiles.ready(id()).length > 0);

  /** Images go to the thumbnails (if the model reads them), anything else to the file chips. */
  const attach = (blobs: readonly Blob[], source: Source) => {
    if (blobs.length === 0) return;
    const conversation = id();
    const images = admitImages(props.conversation);
    const files = admitFiles(props.conversation.workspace);
    setSorting((n) => n + 1);
    void sortAttachments(blobs).then((sorted) => {
      void draftImages.attach(conversation, sorted.images, source, images);
      void draftFiles.attach(conversation, sorted.files, files);
    }).finally(() => { setSorting((n) => n - 1); });
  };
  const pick = async () => {
    attach(await pickFiles({ accept: "", multiple: true }), "pick");
  };
  const drop = createImageDrop((files) => { attach(files, "drop"); }, (pasted) => { attach(pasted, "paste"); });

  const send = async () => {
    if (!canSend()) return;
    const conversation = id();
    const message = text();
    const sent = draftImages.ready(conversation);
    const sentFiles = draftFiles.ready(conversation);
    setBusy(true);
    setError(null);
    try {
      await sendMessage(conversation, message, [...sent.map((i) => i.attachment), ...sentFiles.map((f) => f.attachment)]);
      // The message shows them at once, without asking the server for what the shell holds.
      for (const image of sent) if (image.src) attachmentCache.put(image.attachment, image.src);
      // Only what was sent leaves the draft: the box stays editable while it goes, and what was
      // typed or attached meanwhile stays.
      setDraft(conversation, draftAfterSend(draftOf(conversation), message));
      dropNote(conversation);
      draftImages.sent(conversation, new Set(sent.map((i) => i.key)));
      draftFiles.sent(conversation, new Set(sentFiles.map((f) => f.key)));
    } catch (err) {
      // A conversation ended meanwhile (`-32002`, reason `ended`) says so in the foot's words;
      // once its state arrives, this form gives way to the ended foot.
      setError(conflictReason(err) === "ended" ? ENDED : messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  // Done and End beside Send, as the ⋯ menu allows them (Reopen is not needed: a done conversation takes a message).
  const [stateBusy, setStateBusy] = createSignal(false);
  // As the ⋯ menu: the folder's end actions replace End (ComposerEnd.tsx), and a shared folder's End says it stays.
  // While its folder's plugins load, End waits (it may be a menu of end actions); once they failed to
  // load, End is the plain one, as the ⋯ menu then offers, so the conversation can still be ended.
  const endState = useEndActionState(() => props.conversation);
  const endsLoading = () => !endState.ready() && endState.error() === null;
  const offers = () => conversationOffers(props.conversation, COMPOSER_PLACE, endState.actions());
  const stateButtons = () => offers().states.filter((o) => o.action !== "reopen");
  const setState = async (to: StateOffer["to"]) => {
    if (stateBusy()) return;
    setStateBusy(true);
    setError(null);
    let outcome: Awaited<ReturnType<typeof setStateWithUndo>>;
    try {
      outcome = await setStateWithUndo(props.conversation, to);
    } catch (err) {
      setError(messageOf(err));
      setStateBusy(false);
      return;
    }
    setStateBusy(false);
    // The person kept a secret conversation open: nothing ended, so stay in it.
    if (outcome === "cancelled") return;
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

  // The form's top line resizes the text box: dragged up it grows, kept per machine (state/layout.ts);
  // a double-click hands it back to its text.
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
    if (held()) return cvt("composer.compacting");
    switch (props.conversation.state) {
      case "working":
        return cvt("composer.working", { agent: asker() });
      case "needs-you":
      case "interrupted":
        return cvt("composer.needsYou", { agent: asker() });
      default:
        return null;
    }
  };

  return (
    <form
      ref={(el) => { form = el; clearOfToasts(el); }}
      class={L.COMPOSER_FORM}
      data-dropping={drop.dragging() ? "" : undefined}
      onSubmit={(e) => { e.preventDefault(); void send(); }}
      onDragEnter={drop.onDragEnter}
      onDragOver={drop.onDragOver}
      onDragLeave={drop.onDragLeave}
      onDrop={drop.onDrop}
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
      <UnusableStrip provider={props.conversation.provider} class={L.DEMO_IN_COMPOSER} />
      <PreparedNote conversation={props.conversation} />
      <ProposedNote conversation={props.conversation} draft={text()} onTake={take} />
      <NextMessage conversation={props.conversation} draft={text()} onTake={take} />
      <div
        class={cx(L.COMPOSER_BOX, drop.dragging() && I.DROPPING)}
        style={composerHeight() === null ? undefined : { "--composer-h": `${height()}px` }}
      >
        <Show when={images().length > 0}>
          <DraftImageStrip images={images()} onRemove={(key) => { draftImages.remove(id(), key); }} />
        </Show>
        <Show when={files().length > 0}>
          <DraftFileStrip files={files()} onRemove={(key) => { draftFiles.remove(id(), key); }} />
        </Show>
        <TextArea
          onPaste={drop.onPaste}
          rows={2}
          grow={composerHeight() === null ? GROW : undefined}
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
          <Chip icon="paperclip" aria-label="Attach" title={fwt("attach.title")} data-action="attach" onPress={() => { void pick(); }} />
          <span class="flex-1" />
          <For each={stateButtons()}>
            {(offer) => (
              <Button
                emphasis="low"
                icon={STATE_ITEM[offer.action].icon}
                disabled={offer.why !== null || stateBusy() || held() || (offer.action === "ended" && endsLoading())}
                title={offer.why ?? (held() ? cvt("composer.compactingTitle") : offer.action === "ended" && endsLoading() ? END_LOADING : offer.detail === undefined ? STATE_TITLE[offer.action] : `${STATE_TITLE[offer.action]}: ${offer.detail}`)}
                data-action={`state-${offer.action}`}
                onPress={() => { void setState(offer.to); }}
              >
                {offer.action === "done" ? "Done" : "End"}
              </Button>
            )}
          </For>
          <Show when={offers().ends.length > 0}>
            <ComposerEnd
              conversation={id()}
              actions={offers().ends}
              disabled={stateBusy() || held()}
              title={held() ? cvt("composer.compactingTitle") : undefined}
            />
          </Show>
          <Button
            tone="primary"
            type="submit"
            disabled={!canSend()}
            title={sendTitle()}
            data-action="send"
            data-held={held() ? "compacting" : undefined}
            data-send-mode={mode() ?? undefined}
          >
            Send ↵
          </Button>
        </div>
      </div>
      <Show when={drop.dragging()}><p class={I.DROP_HINT} aria-hidden="true">{fwt("drop.hint")}</p></Show>
      <Show when={refused() ?? draftImages.noticeOf(id())}>{(m) => <p class={I.NOTICE} role="alert" data-image-notice>{m()}</p>}</Show>
      <Show when={draftFiles.noticeOf(id())}>{(m) => <p class={I.NOTICE} role="alert" data-file-notice>{m()}</p>}</Show>
      <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="Composer: send" message={m()} details={{ Conversation: props.conversation.id }} /></>}</Show>
      <Show when={hint()}>{(h) => <output class={cx(L.HINT, "block")}>{h()}</output>}</Show>
    </form>
  );
}
