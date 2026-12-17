// The review of a conversation an agent prepared (`papote.call_agent`, mode `new`): while its task
// is unsent (suggestion.ts's `preparedReview`), it stands in the place of the messages and the
// composer, under the conversation's head. It says who prepared it, with a link to that
// conversation; what it runs with (the agent chip, whose panel changes the agent, provider, model,
// effort and approval level, as in the head) and its approval level by name; where it works (the
// folder it shares with the conversation that prepared it, its own, or the workspace's); and the
// task in a large box, to edit. Nothing is sent by itself: Send (or Ctrl+Enter) sends the box's
// text with `conversation.send`, as the composer does, and the conversation then shows as any other.

import type { Conversation } from "@bindings/Conversation";
import { Match, Show, Switch, createSignal, createUniqueId, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { agentsOf, chooseFor } from "../../state/choices";
import { knownConversation, messageOf, sendMessage } from "../../state/client";
import { cvt, cvtAround } from "../../state/conversationStrings";
import { levelLine, levelName, loadLevels } from "../../state/levels";
import { agentLabel } from "../../state/pame";
import { requestComposerFocus } from "../../state/preparedNotes";
import { conversationHref, followLink } from "../../state/router";
import { sharedFolderNote, workPlace } from "../../state/sharedFolder";
import { Button, Code, TextArea } from "../lib";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import { AgentChip } from "./AgentChip";
import * as L from "./look";
import type { PreparedReview } from "./suggestion";
import { WorkingFolderChip } from "./WorkingFolderChip";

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
  const titleId = createUniqueId();
  const id = () => props.conversation.id;
  const sentText = () => {
    const s = sent();
    return s !== null && s.conversation === id() ? s.text : undefined;
  };
  const text = () => sentText() ?? editedOf(id()) ?? props.review.task;
  // While Send runs, and once it is done, the box takes no typing: what it would take is lost.
  const locked = () => busy() || sentText() !== undefined;
  const canSend = () => !locked() && text().trim() !== "";
  // The approval level's name, when it is one of the person's own.
  onMount(() => { void loadLevels(); });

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
      // The composer takes this panel's place: the focus goes to it.
      requestComposerFocus(conversation);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  const preparer = () => props.review.by.conversation;
  const preparerHref = () => conversationHref(props.frame, preparer(), props.conversation.workspace);
  const preparerTitle = () => {
    const title = knownConversation(preparer())?.title.trim() ?? "";
    return title === "" ? cvt("review.openPreparer") : cvt("review.openPreparerTitled", { title });
  };
  const lead = () => cvtAround("review.preparedBy", "agent");
  const place = () => workPlace(props.conversation);
  const folder = () => {
    const p = place();
    return p.kind === "shared" || p.kind === "own" ? p.folder : undefined;
  };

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
          {agentLabel(props.review.by.agent, agentsOf(props.conversation.workspace))}
        </a>
        {lead()[1]}
      </p>
      <dl class={L.REVIEW_FACTS}>
        <dt>{cvt("review.runsWith")}</dt>
        <dd data-review-fact="runs-with">
          <AgentChip
            value={props.conversation}
            workspace={props.conversation.workspace}
            panelId={`review-pame-${id()}`}
            conversation={props.conversation}
            onChoose={(choice) => chooseFor(id(), choice)}
          />
        </dd>
        <dt>{cvt("review.approval")}</dt>
        <dd data-review-fact="approval" data-approval={props.conversation.approvalMode}>
          <span>{levelName(props.conversation.approvalMode)}</span>
          <span class={L.HINT}>{levelLine(props.conversation.approvalMode)}</span>
        </dd>
        <dt>{cvt("review.worksIn")}</dt>
        <dd data-review-fact="works-in" data-work-place={place().kind}>
          <Switch>
            <Match when={folder()}>
              {(f) => (
                <>
                  <WorkingFolderChip folder={f()} panelId={`review-wf-${id()}`} workspace={props.conversation.workspace} note={sharedFolderNote(props.conversation)} />
                  <Code>{f().path}</Code>
                  <span class={L.HINT}>{cvt(place().kind === "shared" ? "review.folder.shared" : "review.folder.own")}</span>
                </>
              )}
            </Match>
            <Match when={place().kind === "own-pending"}>{cvt("review.folder.ownPending")}</Match>
            <Match when={true}>
              <span>{cvt("review.folder.workspace")}</span>
              <Show when={props.workspaceFolder}>{(path) => <Code>{path()}</Code>}</Show>
            </Match>
          </Switch>
        </dd>
      </dl>
      <p class={cx(L.HINT, "m-0")}>{cvt("review.change")}</p>
      <form class={L.REVIEW_FORM} onSubmit={(e) => { e.preventDefault(); void send(); }}>
        <TextArea
          label={cvt("review.task")}
          class={L.REVIEW_TASK}
          rows={14}
          value={text()}
          readOnly={locked()}
          aria-busy={busy()}
          data-review-task=""
          onInput={(v) => { setEdited((all) => ({ ...all, [id()]: v })); }}
          onSubmit={() => { void send(); }}
        />
        <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-review-error="">{m()}</p><InvestigateError surface="conversation-panel" area="Review panel" message={m()} /></>}</Show>
        <div class={L.REVIEW_TOOLS}>
          <span class={L.HINT}>{cvt("review.hint")}</span>
          <Button tone="primary" type="submit" disabled={!canSend()} data-action="send-review">
            {busy() ? cvt("review.sending") : cvt("review.send")}
          </Button>
        </div>
      </form>
    </section>
  );
}
