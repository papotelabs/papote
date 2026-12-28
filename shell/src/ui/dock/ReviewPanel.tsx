// The review of a conversation an agent prepared (`papote.call_agent`, mode `new`): while its task
// is unsent (suggestion.ts's `preparedReview`), it stands in the place of the messages and the
// composer, under the conversation's head. It says who prepared it, with a link to that
// conversation; its setup, each part saved at once (ReviewSetup.tsx: title, agent, provider, model,
// effort, approval level, working folder, tags); and the task in a large box, to edit. Nothing is
// sent by itself: Send (or Enter) sends the box's text with `conversation.send`, as the
// composer does, and the conversation then shows as any other. Reject asks for an optional reason
// in place, then `conversation.reject` deletes it as Delete does (the same Undo toast; the panel
// closes) and tells the conversation that prepared it.

import type { Conversation } from "@bindings/Conversation";
import { Show, createSignal, createUniqueId } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { agentsOf } from "../../state/choices";
import { knownConversation, messageOf, sendMessage } from "../../state/client";
import { rejectWithUndo } from "../../state/conversationDelete";
import { cvt, cvtAround } from "../../state/conversationStrings";
import { agentLabel } from "../../state/pame";
import { requestComposerFocus } from "../../state/preparedNotes";
import { conversationHref, followLink } from "../../state/router";
import { Button, TextArea, TextField } from "../lib";
import { FORM_ERROR } from "../look";
import * as L from "./look";
import { ReviewSetup } from "./ReviewSetup";
import type { PreparedReview } from "./suggestion";

/** The task as the person edited it, per conversation, this session; unset, the box holds it as prepared. */
const [edited, setEdited] = createSignal<Record<string, string>>({});

function editedOf(conversation: string): string | undefined {
  const all = edited();
  return Object.hasOwn(all, conversation) ? all[conversation] : undefined;
}

function forgetEdit(conversation: string): void {
  setEdited((all) => Object.fromEntries(Object.entries(all).filter(([id]) => id !== conversation)));
}

export function ReviewPanel(props: {
  conversation: Conversation;
  review: PreparedReview;
  /** The workspace of the panel that shows it (null on Home): where the link to the preparing conversation opens. */
  frame: string | null;
  /** The workspace folder's path, when it is known. */
  workspaceFolder: string | null;
}) {
  const [busy, setBusy] = createSignal(false);
  // The task once the server took it: the panel holds it, read-only and unsendable, until the
  // conversation's patch closes the review (a frame later), so a second Ctrl+Enter meanwhile
  // never sends the prepared task again. Per conversation, should the panel be reused for another.
  const [sent, setSent] = createSignal<{ conversation: string; text: string } | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  // Reject's question, open for one conversation, and its reason as typed.
  const [rejecting, setRejecting] = createSignal<string | null>(null);
  const [reason, setReason] = createSignal("");
  const [rejectBusy, setRejectBusy] = createSignal(false);
  const titleId = createUniqueId();
  const id = () => props.conversation.id;
  const sentText = () => {
    const s = sent();
    return s !== null && s.conversation === id() ? s.text : undefined;
  };
  const text = () => sentText() ?? editedOf(id()) ?? props.review.task;
  // While Send or Reject runs, and once sent, the box takes no typing: what it would take is lost.
  const locked = () => busy() || rejectBusy() || sentText() !== undefined;
  const canSend = () => !locked() && text().trim() !== "";
  const asking = () => rejecting() === id();

  const send = async () => {
    if (!canSend()) return;
    const conversation = id();
    const body = text();
    setBusy(true);
    setError(null);
    try {
      await sendMessage(conversation, body);
      setSent({ conversation, text: body });
      forgetEdit(conversation);
      setRejecting(null);
      // The composer takes this panel's place: the focus goes to it.
      requestComposerFocus(conversation);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  const askReject = () => {
    setReason("");
    setError(null);
    setRejecting(id());
  };
  let rejectButton: HTMLButtonElement | undefined;
  const cancelReject = () => {
    setRejecting(null);
    setReason("");
    // The question is gone: the focus goes back to the button that opened it.
    queueMicrotask(() => rejectButton?.focus());
  };
  const reject = async () => {
    if (!asking() || locked()) return;
    const conversation = id();
    setRejectBusy(true);
    setError(null);
    try {
      // The conversation leaves as a deleted one does: the panel goes with it.
      await rejectWithUndo(conversation, reason(), props.conversation.title);
      forgetEdit(conversation);
      setRejecting(null);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setRejectBusy(false);
    }
  };

  const preparer = () => props.review.by.conversation;
  const preparerHref = () => conversationHref(props.frame, preparer(), props.conversation.workspace);
  const preparerTitle = () => {
    const title = knownConversation(preparer())?.title.trim() ?? "";
    return title === "" ? cvt("review.openPreparer") : cvt("review.openPreparerTitled", { title });
  };
  const preparerName = () => agentLabel(props.review.by.agent, agentsOf(props.conversation.workspace));
  const lead = () => cvtAround("review.preparedBy", "agent");

  return (
    <section class={L.REVIEW} aria-labelledby={titleId} data-review={id()}>
      <h3 class={L.REVIEW_TITLE} id={titleId}>{cvt("review.title")}</h3>
      <p class={L.REVIEW_LEAD} data-review-by={props.review.by.agent}>
        {lead()[0]}
        <a
          class={L.TOOL_LINK}
          href={preparerHref()}
          title={preparerTitle()}
          data-action="open-preparer"
          onClick={(e) => { followLink(e, preparerHref()); }}
        >
          {preparerName()}
        </a>
        {lead()[1]}
      </p>
      <ReviewSetup
        conversation={props.conversation}
        preparer={preparer()}
        workspaceFolder={props.workspaceFolder}
        locked={locked()}
        onError={setError}
      />
      <form class={L.REVIEW_FORM} onSubmit={(e) => { e.preventDefault(); void send(); }}>
        <TextArea
          label={cvt("review.task")}
          class={L.REVIEW_TASK}
          rows={3}
          grow={0.5}
          value={text()}
          readOnly={locked()}
          aria-busy={busy()}
          data-review-task=""
          onInput={(v) => { setEdited((all) => ({ ...all, [id()]: v })); }}
          onKeyDown={(e) => {
            // Enter sends, Ctrl+Enter too; Shift+Enter is a new line. A second press finds it locked.
            if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
            e.preventDefault();
            void send();
          }}
        />
        <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-review-error="">{m()}</p><InvestigateError surface="conversation-panel" area="Review panel" message={m()} /></>}</Show>
        <div class={L.REVIEW_TOOLS}>
          <span class={L.HINT}>{cvt("review.hint")}</span>
          <span class={L.REVIEW_ACTIONS}>
            <Button ref={(el: HTMLButtonElement) => { rejectButton = el; }} tone="danger" emphasis="low" disabled={locked() || asking()} aria-expanded={asking()} data-action="reject-review" onPress={askReject}>
              {cvt("review.reject")}
            </Button>
            <Button tone="primary" type="submit" disabled={!canSend()} data-action="send-review">
              {busy() ? cvt("review.sending") : cvt("review.send")}
            </Button>
          </span>
        </div>
      </form>
      <Show when={asking()}>
        <div
          class={L.REVIEW_REJECT}
          role="group"
          aria-label={cvt("review.reject")}
          data-review-reject=""
          onKeyDown={(e) => { if (e.key === "Escape" && !rejectBusy()) { e.stopPropagation(); cancelReject(); } }}
        >
          <TextField
            label={cvt("review.rejectReason", { agent: preparerName() })}
            value={reason()}
            maxLength={2000}
            autoFocus
            disabled={rejectBusy()}
            data-review-reason=""
            onInput={setReason}
            onSubmit={() => { void reject(); }}
          />
          <p class={L.REVIEW_NOTE}>{cvt("review.rejectNote", { agent: preparerName() })}</p>
          <div class={L.REVIEW_REJECT_BUTTONS}>
            <Button disabled={rejectBusy()} data-action="cancel-reject" onPress={cancelReject}>{cvt("review.rejectCancel")}</Button>
            <Button tone="danger" disabled={rejectBusy()} data-action="confirm-reject" onPress={() => { void reject(); }}>
              {rejectBusy() ? cvt("review.rejecting") : cvt("review.rejectConfirm")}
            </Button>
          </div>
        </div>
      </Show>
    </section>
  );
}
