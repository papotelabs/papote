// The pickers the conversation menus open (ConversationMenu.tsx's ⋯ menu, RowMenu.tsx's right-click
// menu, the header's): "Move to a workspace…" (mockup: home.html, #cv-move), "Compact with…", and the
// workspaces to move to, which the bulk move (BulkItems.tsx) lists too.

import { cx } from "../lib/native";
import type { Conversation } from "@bindings/Conversation";
import { Show, createSignal, createUniqueId } from "solid-js";
import { messageOf, moveConversation, workspaces } from "../../state/client";
import { runCompaction } from "../../state/conversationCompact";
import { choices } from "../../state/choices";
import { canMove } from "../../state/conversationMenu";
import { dmt } from "../../state/dockMenuStrings";
import { wt } from "../../state/workspaceStrings";
import { avatarOfWorkspace } from "../../state/workspaceAvatars";
import { WorkspaceAvatar } from "../brand/Avatar";
import { Button, Listbox, Popover } from "../lib";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";
import * as L from "./look";

/**
 * The move picker in its popover. `anchor` is the element it opened from (a press on it is not
 * outside); `near` places it without that. `onClose` gives focus back.
 */
export function MovePopover(props: {
  id: string;
  open: boolean;
  conversation: Conversation;
  anchor?: HTMLElement;
  near?: HTMLElement;
  placement: "bottom-start" | "bottom-end";
  onClose: () => void;
}) {
  return (
    <Popover
      open={props.open}
      anchor={props.anchor}
      near={props.near}
      placement={props.placement}
      label="Move to a workspace"
      id={props.id}
      class={L.MOVE_POP}
      onClose={() => { props.onClose(); }}
    >
      <MovePicker conversation={props.conversation} onClose={() => { props.onClose(); }} />
    </Popover>
  );
}

/**
 * The picker of the model to compact with, in its popover: every model of every configured
 * provider, the conversation's own first. Picking one compacts at once (a toast says how it went).
 */
export function CompactPopover(props: {
  id: string;
  open: boolean;
  conversation: Conversation;
  anchor?: HTMLElement;
  near?: HTMLElement;
  placement: "bottom-start" | "bottom-end";
  onClose: () => void;
}) {
  const labelId = createUniqueId();
  const own = () => `${props.conversation.provider}/${props.conversation.model}`;
  const options = () => {
    // A model that bears its provider's name (the demo's) is named once.
    const all = (choices.options?.providers ?? []).flatMap((p) =>
      p.models.map((m) => ({
        value: `${p.id}/${m.id}`,
        label: m.label.toLowerCase().includes(p.label.toLowerCase()) ? m.label : `${p.label} · ${m.label}`,
        detail: undefined as string | undefined,
      })),
    );
    const mine = all.filter((o) => o.value === own()).map((o) => ({ ...o, detail: dmt("compact.own") }));
    return [...mine, ...all.filter((o) => o.value !== own())];
  };
  const pick = (value: string) => {
    const slash = value.indexOf("/");
    const provider = value.slice(0, slash);
    const model = value.slice(slash + 1);
    props.onClose();
    // Its own model: the provider's own compaction is tried first, as with Compact.
    void runCompaction(props.conversation.id, value === own() ? undefined : { provider, model });
  };
  return (
    <Popover
      open={props.open}
      anchor={props.anchor}
      near={props.near}
      placement={props.placement}
      label="Compact with a model"
      id={props.id}
      class={L.MOVE_POP}
      onClose={() => { props.onClose(); }}
    >
      <span class={L.POP_LABEL} id={labelId}>Compact with</span>
      <Show
        when={choices.status === "ready" && options().length > 0}
        fallback={<output class="text-xs text-muted block">{choices.status === "error" ? `The models could not be listed: ${choices.error ?? ""}` : "Loading the models…"}</output>}
      >
        <Listbox aria-labelledby={labelId} data-picker="compact" options={options()} onChange={pick} />
      </Show>
      <p class={L.MOVE_NOTE}>A summary replaces the earlier messages in what the model reads; you still see them all. Its cost counts in the conversation.</p>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button emphasis="low" onPress={() => { props.onClose(); }}>Cancel</Button>
      </div>
    </Popover>
  );
}

/** One way only, on the person's turn or once done; everything carries over, only its workspace changes. */
function MovePicker(props: { conversation: Conversation; onClose: () => void }) {
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const labelId = createUniqueId();
  const movable = () => canMove(props.conversation.state);
  const move = async (slug: string) => {
    if (busy() !== null || !movable()) return;
    setBusy(slug);
    setError(null);
    try {
      await moveConversation(props.conversation.id, slug);
      props.onClose();
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(null);
    }
  };
  return (
    <>
      <span class={L.POP_LABEL} id={labelId}>Move to</span>
      <WorkspaceChoices labelledBy={labelId} busy={busy()} disabled={!movable()} onPick={(slug) => void move(slug)} />
      <Show
        when={movable()}
        fallback={
          <output class={cx(L.MOVE_NOTE, "block")}>
            {props.conversation.state === "ended"
              ? "It has ended: reopen it to move it."
              : "It can be moved once it is your turn: not while the Assistant works or a card waits."}
          </output>
        }
      >
        <p class={L.MOVE_NOTE}>Its messages, cost and model stay. From the next step it gets the workspace's plugins. It cannot be moved back.</p>
      </Show>
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="Conversation menu: move" message={m()} details={{ Conversation: props.conversation.id }} /></>}</Show>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button emphasis="low" onPress={() => { props.onClose(); }}>Cancel</Button>
      </div>
    </>
  );
}

/**
 * The workspaces to move to, as a listbox under the label `labelledBy`, or why there are none.
 * `busy`: the workspace a move to is under way (all are disabled meanwhile).
 */
export function WorkspaceChoices(props: { labelledBy: string; busy: string | null; disabled: boolean; onPick: (slug: string) => void }) {
  return (
    <Show when={workspaces.status === "ready"} fallback={
      <Show
        when={workspaces.status === "error"}
        fallback={<output class="block text-xs text-muted">{wt("home.loading")}</output>}
      >
        <p class={FORM_ERROR} role="alert">{`Your workspaces could not be listed: ${workspaces.error ?? ""}`}</p>
        <InvestigateError surface="conversation-panel" area="Conversation menu: move" message={`Your workspaces could not be listed: ${workspaces.error ?? ""}`} />
      </Show>
    }>
      <Show when={workspaces.list.length > 0} fallback={<p class={L.MOVE_NOTE}>No workspace yet: start one from Home first.</p>}>
        <Listbox
          aria-labelledby={props.labelledBy}
          data-picker="move"
          options={workspaces.list.map((w) => ({ value: w.slug, label: w.name, detail: props.busy === w.slug ? "Moving…" : undefined }))}
          disabled={props.disabled || props.busy !== null}
          lead={(o) => <WorkspaceAvatar slug={o.value} avatar={avatarOfWorkspace(o.value)} size={20} />}
          onChange={(slug) => { props.onPick(slug); }}
        />
        <Show when={props.busy !== null}><output class="sr-only">Moving…</output></Show>
      </Show>
    </Show>
  );
}
