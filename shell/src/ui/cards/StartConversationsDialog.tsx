// The go-ahead card of a plugin view's `conversation.start` (state/conversationStart.ts): a modal
// dialog drawn by the shell from what the server kept, never from what the view sent. It names the
// plugin, lists each conversation (agent, title, the first lines of its task, the whole task on
// demand) and starts nothing until Start; Cancel, Escape and the close button decline.

import { For, Show, createSignal } from "solid-js";
import type { ConversationStartPrepared } from "@bindings/ConversationStartPrepared";
import { cancelStart, confirmStart, startCard, startSending } from "../../state/conversationStart";
import { scs, scsCount } from "../../state/conversationStartStrings";
import { escapeHidden } from "../../state/escapeHidden";
import { Button, Dialog } from "../lib";

/** The id of the line that signs the card, the dialog's accessible description. */
const SIGNED_ID = "start-conversations-signed";
/** How many lines of a task show before "Show the whole task". */
const PREVIEW_LINES = 3;
/** How many characters of a task show before "Show the whole task", for a task that is one long line. */
const PREVIEW_CHARS = 280;

/** The start of `task` that shows first, and whether there is more. */
export function previewOf(task: string): { text: string; more: boolean } {
  const lines = task.split("\n");
  const text = lines.slice(0, PREVIEW_LINES).join("\n").slice(0, PREVIEW_CHARS);
  return { text, more: text.length < task.length };
}

function Entry(props: { entry: ConversationStartPrepared }) {
  const [open, setOpen] = createSignal(false);
  const preview = () => previewOf(props.entry.task);
  return (
    <li class="flex flex-col gap-1 border-bs border-border py-2 first:border-bs-0" data-start-entry="">
      <div class="flex flex-wrap items-baseline gap-x-2">
        <b class="font-semibold" data-start-title="">{escapeHidden(props.entry.title)}</b>
        <span class="text-xs text-muted">{scs("agent")}: <span class="font-mono" data-start-agent="">{escapeHidden(props.entry.agent)}</span></span>
      </div>
      <p class="m-0 whitespace-pre-wrap text-sm text-muted [overflow-wrap:anywhere]" data-start-task="">
        {escapeHidden(open() ? props.entry.task : preview().text)}
        <Show when={!open() && preview().more}>…</Show>
      </p>
      <Show when={preview().more}>
        <div>
          <Button emphasis="low" size="small" aria-expanded={open()} data-action="start-toggle-task" onPress={() => { setOpen(!open()); }}>
            {open() ? scs("showLess") : scs("showAll")}
          </Button>
        </div>
      </Show>
    </li>
  );
}

/** The card, mounted once in the app; open while a start waits for the person. */
export function StartConversationsDialog() {
  return (
    <Dialog
      open={startCard() !== null}
      size="wide"
      title={scsCount("title", startCard()?.conversations.length ?? 0, { plugin: escapeHidden(startCard()?.pluginName ?? "") })}
      closable={!startSending()}
      data-dialog="start-conversations"
      aria-describedby={SIGNED_ID}
      // A stray click on the backdrop must not decline the batch: only Cancel, Escape and × do.
      onClose={(reason) => { if (reason !== "outside") cancelStart(); }}
    >
      <Show when={startCard()}>
        {(card) => (
          <>
            <p id={SIGNED_ID} class="m-0 text-xs text-muted" data-start-signed="">{scs("signed", { plugin: escapeHidden(card().pluginName) })}</p>
            <ul class="m-0 flex list-none flex-col p-0" data-start-list="">
              <For each={card().conversations}>{(entry) => <Entry entry={entry} />}</For>
            </ul>
            <p class="m-0 text-xs text-muted" data-start-note="">{scs("note")}</p>
            <div class="flex flex-wrap items-center justify-end gap-2">
              {/* Focus starts on Cancel, the safe answer; a button pressed while sending keeps its focus (held disabled). */}
              <Button emphasis="low" size="large" autofocus disabled={startSending()} data-action="start-cancel" onPress={() => { cancelStart(); }}>{scs("cancel")}</Button>
              <Button tone="primary" size="large" disabled={startSending()} data-action="start-confirm" onPress={() => { void confirmStart(); }}>
                {startSending() ? scs("starting") : scsCount("start", card().conversations.length)}
              </Button>
            </div>
          </>
        )}
      </Show>
    </Dialog>
  );
}
