// The end dialog (mockups: git-worktrees, pages 7 to 9): ending a conversation with an end action
// of the plugin that made its working folder. It asks the plan (`conversation.endPlan`), draws its
// summary, warnings and blockers, and the fields the plugin lists (how to merge, the drafted
// commit message, the remote and branch, the "I understand" tick), asking the plan again when a
// choice or a tick changes. Its button runs `conversation.end`; a refusal is said under the
// buttons and the conversation is unchanged. Opened from a pending card's choice, it answers that
// card instead, and its Cancel declines the card `cancelled` (state/conversationEnd.ts). A
// conversation that works in a folder it does not own has no end action: nothing opens the dialog
// for it, and open on one it says whose the folder is, its button off. Mounted
// once (App.tsx), with EndKey, which opens it from the shell key `end=<action>`.

import type { EndAction } from "@bindings/EndAction";
import type { EndOption } from "@bindings/EndOption";
import type { EndPlan } from "@bindings/EndPlan";
import { For, Match, Show, Switch, createEffect, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import {
  cancelEnd,
  closeEnd,
  endActionsOf,
  endBlocked,
  endBusy,
  endStillOpen,
  setEndBusy,
  endRefusalText,
  endRequest,
  endValues,
  endedToast,
  endSettledOf,
  fetchEndPlan,
  finishCardOf,
  openEnd,
  pendingEndCard,
  runEnd,
  settleEnd,
  validEdits,
  type EndRequest,
  type EndValues,
} from "../../state/conversationEnd";
import { messageOf, useConversation } from "../../state/client";
import { et } from "../../state/endStrings";
import { endLoses, presentEnd } from "../../state/endSafety";
import { usePlugins } from "../../state/plugins";
import { sharedFolderNote } from "../../state/sharedFolder";
import { endsNow } from "../../state/conversationMenu";
import { conversationParam, currentAddress, endParam, navigate } from "../../state/router";
import { Button, Checkbox, Dialog, Glyph, Segmented, Select, TextArea, TextField } from "../lib";
import { FORM_ERROR } from "../look";
import { CONFIRM_WARNINGS } from "../cards/look";
import { cx } from "../lib/native";
import { MarkdownView } from "../settings/MarkdownView";
import { EndSettledView } from "./EndSettled";

/** What keeps the button off: a box like the warnings', in the danger tone. */
const BLOCKERS = cx(
  "m-0 flex list-none flex-col gap-[0.25rem] rounded-sm bg-bad-bg px-[0.5rem] py-[0.35rem] text-xs leading-[1.45] text-bad-text",
  "[&_li]:flex [&_li]:items-start [&_li]:gap-[0.4rem] [&_li>span]:[overflow-wrap:anywhere] [&_.ui-glyph]:mbs-[0.15rem] [&_.ui-glyph]:flex-none",
);

/** At most this many choices draw as a segmented row; more as a select. */
const SEGMENTS_MAX = 4;

/** The end dialog, for a request opened from a menu, a pending card or an address: not one shown inline. */
export function EndDialog() {
  const modal = () => {
    const r = endRequest();
    return r !== null && r.inline === undefined ? r : null;
  };
  const [shown, setShown] = createSignal<EndAction | null>(null);
  return (
    <Dialog
      open={modal() !== null}
      title={shown()?.title ?? modal()?.action.title ?? ""}
      data-dialog="end"
      data-action={modal()?.action.id}
      data-card={modal()?.card ?? undefined}
      onClose={() => { const r = modal(); if (r !== null && !endBusy()) void cancelEnd(r).finally(() => { if (endRequest() === r) closeEnd(); }); }}
    >
      <Show when={modal()} keyed>{(r) => <EndForm request={r} onShown={setShown} />}</Show>
    </Dialog>
  );
}

/**
 * The end form inside the conversation, under the plugin card whose button opened it (Git's
 * finish card): the same plan, fields and buttons as the dialog, with no modal. Once an end it ran
 * returned a link (a pull request opened), it shows that result in its place (EndSettled.tsx).
 */
export function InlineEnd(props: { card: string }) {
  const here = () => {
    const r = endRequest();
    return r !== null && r.inline === props.card ? r : null;
  };
  const [shown, setShown] = createSignal<EndAction | null>(null);
  return (
    <Show when={here()} keyed fallback={<Show when={endSettledOf(props.card)}>{(s) => <EndSettledView settled={s()} />}</Show>}>
      {(r) => (
        <section
          class="flex flex-col gap-2 rounded-md border border-border bg-bg px-3 py-2"
          aria-label={shown()?.title ?? r.action.title}
          data-end-inline=""
          data-action={r.action.id}
        >
          <h3 class="m-0 text-sm font-semibold">{shown()?.title ?? r.action.title}</h3>
          <EndForm request={r} onShown={setShown} />
        </section>
      )}
    </Show>
  );
}

/** The plan of one request, its fields and its buttons; mounted anew for each request. */
function EndForm(props: { request: EndRequest; onShown?: (action: EndAction) => void }) {
  const r = props.request;
  const [plan, setPlan] = createSignal<EndPlan | null>(null);
  const [planError, setPlanError] = createSignal<string | null>(null);
  const [asking, setAsking] = createSignal(false);
  const [edits, setEdits] = createSignal<EndValues>({});
  const busy = endBusy;
  const setBusy = setEndBusy;
  const snapshot = useConversation(() => r.conversation);
  const [error, setError] = createSignal<string | null>(null);
  /** The latest ask: an answer to an earlier one, landing after it, is dropped. */
  let asked = 0;

  const ask = (values?: EndValues) => {
    const n = ++asked;
    setAsking(true);
    setPlanError(null);
    fetchEndPlan(r, values).then(
      (p) => { if (n === asked && endRequest() === r) { setEdits((e) => validEdits(p.options, e)); setPlan(p); } },
      (err: unknown) => { if (n === asked && endRequest() === r) setPlanError(messageOf(err)); },
    ).finally(() => { if (n === asked) setAsking(false); });
  };
  setBusy(false);
  ask();

  // The conversation moved on (Stop, another client answered the card): nothing is left to ask.
  createEffect(() => {
    const data = snapshot().data;
    if (endRequest() === r && data !== undefined && !busy() && !endStillOpen(r, data)) closeEnd();
  });

  const values = () => endValues(plan()?.options ?? [], edits());
  const blocked = () => {
    const p = plan();
    return p === null ? null : endBlocked(p, values());
  };
  /**
   * Whose the folder is, when it is not the conversation's own (state/sharedFolder.ts): the server
   * refuses the plan and the end, so the form says so in the plan's place and its button stays off.
   * No menu, key or card opens the form for such a conversation: this guards any other way in.
   */
  const shared = () => {
    const c = snapshot().data?.conversation;
    return c === undefined ? null : sharedFolderNote(c);
  };
  const ready = () => plan() !== null && !asking() && !busy() && blocked() === null && shared() === null;

  /** A changed field; a choice or a tick may change the plan, so it is asked again. */
  const edit = (option: EndOption, value: string | boolean) => {
    setEdits((e) => ({ ...e, [option.id]: value }));
    // A card's plan is static: only a form opened from a menu, the address or a plugin card asks again.
    if (r.card === null && (option.kind === "choice" || option.kind === "check")) ask(values());
  };

  const confirm = () => {
    if (endRequest() !== r || !ready()) return;
    setBusy(true);
    setError(null);
    runEnd(r, values()).then(
      (result) => { settleEnd(r, result); if (endRequest() === r) closeEnd(); endedToast(result); },
      (err: unknown) => { if (endRequest() !== r) return; setError(endRefusalText(err)); setBusy(false); },
    );
  };
  const cancel = () => {
    if (endRequest() !== r || busy()) return;
    setBusy(true);
    cancelEnd(r).then(
      () => { if (endRequest() === r) closeEnd(); },
      (err: unknown) => { if (endRequest() !== r) return; setError(et("cancelFailed", { message: messageOf(err) })); setBusy(false); },
    );
  };

  /**
   * The action as shown: its safe title, not red, when its plan says it loses nothing; before the
   * plan comes, as the menu last knew it (state/endSafety.ts).
   */
  const action = (): EndAction => {
    // A failed request leaves no answer to trust: the declared title and danger until one succeeds.
    if (planError() !== null) return r.action;
    const p = plan();
    return presentEnd(r.action, p === null ? endLoses(r.conversation, r.action.id, r.card) : p.loses);
  };
  // The title above the form (dialog or inline heading) follows the shown action.
  createEffect(() => { props.onShown?.(action()); });
  return (
    <>
      <Switch>
        <Match when={shared()}>
          {(note) => <p class="m-0 text-sm" role="note" data-end-shared="">{note()}</p>}
        </Match>
        <Match when={plan()}>
          {(p) => (
            <>
              <Show when={p().summary.trim() !== ""}>
                {/* The plugin's end action wrote the summary: no code copy button, as no grant is read here. */}
                <div data-end-summary=""><MarkdownView text={p().summary} plugin="papote" look="notes" /></div>
              </Show>
              <Show when={p().warnings.length > 0}>
                <ul class={CONFIRM_WARNINGS} aria-label={et("warnings")} data-end-warnings="">
                  <For each={p().warnings}>{(w) => <li><Glyph name="triangle-alert" /><span>{w}</span></li>}</For>
                </ul>
              </Show>
              <Show when={p().blockers.length > 0}>
                <ul class={BLOCKERS} aria-label={et("blockers")} data-end-blockers="">
                  <For each={p().blockers}>{(b) => <li data-reason={b.reason}><Glyph name="circle-x" /><span>{b.message}</span></li>}</For>
                </ul>
              </Show>
              <For each={p().options}>
                {(o) => <EndField option={o} value={values()[o.id] ?? o.value} disabled={busy()} onChange={(v) => { edit(o, v); }} />}
              </For>
            </>
          )}
        </Match>
        <Match when={planError()}>
          {(m) => (
            <div class="flex flex-col items-start gap-2">
              <p class={FORM_ERROR} role="alert">{et("planFailed", { message: m() })}</p>
              <Button emphasis="low" data-action="retry" onPress={() => { ask(); }}>{et("retry")}</Button>
            </div>
          )}
        </Match>
        <Match when={true}>
          <output class="block text-sm text-muted" data-end-loading="">{et("loading")}</output>
        </Match>
      </Switch>
      <Show when={r.card}>
        <p class="m-0 text-xs text-muted" data-end-card="">{et("fromCard")}</p>
      </Show>
      <Show when={error()}>{(m) => <><p class={FORM_ERROR} role="alert" data-end-error="">{m()}</p><InvestigateError surface="conversation-panel" area="End conversation dialog" message={m()} /></>}</Show>
      <div class="flex items-center justify-end gap-2">
        <Button emphasis="low" disabled={busy()} data-action="cancel" onPress={cancel}>{et("cancel")}</Button>
        <Button
          tone={action().danger === true ? "danger" : "primary"}
          icon={action().icon}
          disabled={!ready()}
          title={shared() ?? blocked() ?? undefined}
          data-action="end"
          onPress={confirm}
        >
          {busy() ? et("working") : action().title}
        </Button>
      </div>
    </>
  );
}

/** One field of the plan, drawn by its kind; a choice with a single choice is read-only text. */
function EndField(props: { option: EndOption; value: string | boolean; disabled: boolean; onChange: (value: string | boolean) => void }) {
  const text = () => (typeof props.value === "string" ? props.value : "");
  const choices = () => (props.option.choices ?? []).map((c) => ({ value: c.id, label: c.title }));
  return (
    <div class="flex flex-col gap-1" data-end-option={props.option.id} data-kind={props.option.kind}>
      <Switch>
        <Match when={props.option.kind === "choice" && choices().length === 1}>
          <span class="text-xs text-muted">{props.option.title}</span>
          <span class="text-sm" data-end-fixed="">{props.option.choices?.[0]?.title ?? text()}</span>
        </Match>
        <Match when={props.option.kind === "choice" && choices().length <= SEGMENTS_MAX}>
          <span class="text-xs text-muted" aria-hidden="true">{props.option.title}</span>
          <Segmented label={props.option.title} value={text()} options={choices()} disabled={props.disabled} onChange={(v) => { props.onChange(v); }} />
        </Match>
        <Match when={props.option.kind === "choice"}>
          <Select label={props.option.title} value={text()} options={choices()} disabled={props.disabled} onChange={(v) => { props.onChange(v); }} />
        </Match>
        <Match when={props.option.kind === "text"}>
          <TextField label={props.option.title} value={text()} disabled={props.disabled} onInput={(v) => { props.onChange(v); }} />
        </Match>
        <Match when={props.option.kind === "multiline"}>
          <TextArea label={props.option.title} value={text()} rows={7} disabled={props.disabled} onInput={(v) => { props.onChange(v); }} />
        </Match>
        <Match when={props.option.kind === "check"}>
          <Checkbox label={props.option.title} checked={props.value === true} disabled={props.disabled} onChange={(v) => { props.onChange(v); }} />
        </Match>
      </Switch>
    </div>
  );
}

/**
 * The shell key `end=<action>`: opens the end dialog for the open conversation (`c`) once its
 * header and its workspace's plugins are known, answering the filler's pending card that offers
 * that action if there is one, then takes the key out of the address. Ignored when the
 * conversation has no such action. While a turn runs with no card to answer, the key stays in the
 * address and the dialog opens when the turn ends (a click on a card left mid-turn is not lost).
 */
export function EndKey() {
  const wanted = () => (endParam() === null ? null : conversationParam());
  const conversation = useConversation(wanted);
  const plugins = usePlugins(() => conversation().data?.conversation.workspace ?? null);
  createEffect(() => {
    const action = endParam();
    const snapshot = conversation().data;
    if (action === null) return;
    // A key with no conversation would open on the next one clicked.
    if (wanted() === null) { dropKey(); return; }
    if (snapshot === undefined) {
      if (conversation().status === "error") dropKey();
      return;
    }
    const c = snapshot.conversation;
    if (c.workingFolder !== undefined && c.workspace !== null && plugins().data === undefined && plugins().status !== "error") return;
    const found = endActionsOf(c, plugins().data).find((a) => a.id === action);
    const card = pendingEndCard(snapshot.cards, c.workingFolder?.plugin, action);
    // A turn is running: the person's click waits for it to end, then opens the dialog.
    if (found !== undefined && card === null && c.state === "working") return;
    // Waiting on a card of another kind: nothing here ends it.
    // Opened from the worktree's finish card: the form shows under that card, not in a dialog.
    const inline = card === null ? finishCardOf(snapshot.cards, c.workingFolder?.plugin) : null;
    if (found !== undefined && (card !== null || endsNow(c.state))) {
      openEnd({ conversation: c.id, action: found, card, ...(inline === null ? {} : { inline }) });
    }
    dropKey();
  });
  return null;
}

/** The address without `?end`, in place: the key only opens the dialog. */
function dropKey(): void {
  const url = new URL(currentAddress(), "https://papote.invalid");
  url.searchParams.delete("end");
  navigate(`${url.pathname}${url.search}${location.hash}`, { replace: true, exact: true });
}
