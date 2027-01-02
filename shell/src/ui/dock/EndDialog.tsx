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
import { For, Match, Show, Switch, createEffect, createSignal, onCleanup, onMount } from "solid-js";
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
  isEndRefusal,
  endRequest,
  endValues,
  endedToast,
  fetchEndPlan,
  openEnd,
  pendingEndCard,
  runEnd,
  validEdits,
  type EndRequest,
  type EndValues,
} from "../../state/conversationEnd";
import { isRecord } from "../../api/patch";
import { messageOf, useConversation } from "../../state/client";
import { keptStore } from "../../state/kept";
import { et } from "../../state/endStrings";
import { endLoses, presentEnd } from "../../state/endSafety";
import { usePlugins } from "../../state/plugins";
import { sharedFolderNote } from "../../state/sharedFolder";
import { endsNow } from "../../state/conversationMenu";
import { conversationParam, currentAddress, endParam, navigate } from "../../state/router";
import { Button, Checkbox, Dialog, DialogFooter, Glyph, Segmented, Select, TextArea, TextField } from "../lib";
import { FORM_ERROR } from "../look";
import { CONFIRM_WARNINGS } from "../cards/look";
import { cx } from "../lib/native";
import { MarkdownView } from "../settings/MarkdownView";

/** What keeps the button off: a box like the warnings', in the danger tone. */
const BLOCKERS = cx(
  "m-0 flex list-none flex-col gap-[0.25rem] rounded-sm bg-bad-bg px-[0.5rem] py-[0.35rem] text-xs leading-[1.45] text-bad-text",
  "[&_li]:flex [&_li]:items-start [&_li]:gap-[0.4rem] [&_li>span]:[overflow-wrap:anywhere] [&_.ui-glyph]:mbs-[0.15rem] [&_.ui-glyph]:flex-none",
);

/**
 * The plan and its fields, scrolling on their own in a dialog taller than the window, so the
 * reason for a refusal and the buttons under them stay in view (QA: a refusal said at the very
 * bottom, out of sight). Its focus rings keep their room inside the box that scrolls.
 */
const FIELDS = "flex min-block-0 flex-[0_1_auto] flex-col gap-3 overflow-auto -m-1 p-1";

/** At most this many choices draw as a segmented row; more as a select. */
const SEGMENTS_MAX = 4;

/** The text typed in an end dialog's fields, per `<conversation>/<action>`: a draft, gone once ended or cancelled. */
const endDrafts = keptStore<Record<string, string> | null>(
  "dock.end.typed",
  null,
  (v) => (isRecord(v) && Object.values(v).every((t) => typeof t === "string" && t.length <= 20_000) ? (v as Record<string, string>) : undefined),
  { scope: "conversation", draft: true },
);

/**
 * The kinds of option the dialog draws. A kind newer than this shell draws nothing, title
 * included, rather than a field it cannot fill in; its value is still sent as the plan gave it
 * (`endValues`).
 */
const DRAWN_KINDS: ReadonlySet<string> = new Set(["choice", "text", "multiline", "check"]);
const drawn = (o: EndOption): boolean => DRAWN_KINDS.has(o.kind);

/** The end dialog, for a request opened from a menu, a pending card or an address. */
export function EndDialog() {
  const modal = () => endRequest();
  const [shown, setShown] = createSignal<EndAction | null>(null);
  /** The open form's Cancel: Escape and ✕ go through it, so a press waiting for a plan is dropped too. */
  let cancelForm: (() => void) | undefined;
  return (
    <Dialog
      open={modal() !== null}
      title={shown()?.title ?? modal()?.action.title ?? ""}
      data-dialog="end"
      data-action={modal()?.action.id}
      data-card={modal()?.card ?? undefined}
      // Through the form's Cancel, which drops the typed text too (EndForm).
      onClose={() => { cancelForm?.(); }}
    >
      <Show when={modal()} keyed>{(r) => <EndForm request={r} onShown={setShown} cancelRef={(f) => { cancelForm = f; }} />}</Show>
    </Dialog>
  );
}

/**
 * What a press acts on: the plan as drawn and the values it would send. A press that waited for
 * a plan asked again runs only when this is unchanged, so it never ends on a plan nobody saw.
 */
const drawnKey = (p: EndPlan | null, values: EndValues): string =>
  JSON.stringify(p === null ? null : { summary: p.summary, warnings: p.warnings, blockers: p.blockers, loses: p.loses, options: p.options, values });

/** The plan of one request, its fields and its buttons; mounted anew for each request. */
function EndForm(props: { request: EndRequest; onShown?: (action: EndAction) => void; cancelRef?: (cancel: () => void) => void }) {
  const r = props.request;
  const [plan, setPlan] = createSignal<EndPlan | null>(null);
  const [planError, setPlanError] = createSignal<string | null>(null);
  const [asking, setAsking] = createSignal(false);
  // The text typed in its fields comes back after a switch or a reload (kept per conversation and
  // action); a choice or a tick never does: it is asked again, the tick being an acknowledgement.
  const draftKey = `${r.conversation}/${r.action.id}`;
  // Closed by anyone (its buttons, the conversation moving on, the address): a cancel, the text goes.
  // A page that goes away runs no cleanup, so a form open then keeps its text for the next start.
  onCleanup(() => { endDrafts.forget(draftKey); });
  const [edits, setEditsNow] = createSignal<EndValues>(endDrafts.get(draftKey) ?? {});
  const setEdits = (next: (e: EndValues) => EndValues, options: readonly EndOption[] = plan()?.options ?? []) => {
    const e = setEditsNow(next);
    const typed = options.filter((o) => o.kind === "text" || o.kind === "multiline");
    const kept: Record<string, string> = {};
    for (const o of typed) {
      const v = e[o.id];
      if (typeof v === "string") kept[o.id] = v;
    }
    if (Object.keys(kept).length === 0) endDrafts.forget(draftKey);
    else endDrafts.set(draftKey, kept);
  };
  /** A press waits for the plan asked again; Cancel, Escape and ✕ stay live, and drop it. */
  const [waiting, setWaiting] = createSignal(false);
  /** Bumped by each press and each cancel: a waiting press that is no longer the latest does nothing. */
  let presses = 0;
  const busy = endBusy;
  const setBusy = setEndBusy;
  const snapshot = useConversation(() => r.conversation);
  /** What went wrong under the buttons; `refusal`: the plugin's own reason for not ending, an expected outcome. */
  const [error, setError] = createSignal<{ text: string; refusal: boolean } | null>(null);
  /** The latest ask: an answer to an earlier one, landing after it, is dropped. */
  let asked = 0;

  /** Settles when the latest ask has: a press meanwhile waits for it (`confirm`). */
  let latest: Promise<void> = Promise.resolve();
  const ask = (values?: EndValues) => {
    const n = ++asked;
    setAsking(true);
    setPlanError(null);
    latest = fetchEndPlan(r, values).then(
      (p) => { if (n === asked && endRequest() === r) { setEdits((e) => validEdits(p.options, e), p.options); setPlan(p); } },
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
  /** A plan asked again that failed leaves the old one drawn but not to be trusted: off until Retry answers. */
  const endable = () => plan() !== null && planError() === null && blocked() === null && shared() === null;
  /**
   * Whether the button may be pressed. Not off while a changed choice asks the plan again (QA: the
   * button turned off under the focus as a choice changed, and Enter on it did nothing): a press
   * then waits for the new plan (`confirm`).
   */
  const ready = () => endable() && !busy();

  /** A changed field; a choice or a tick may change the plan, so it is asked again. */
  const edit = (option: EndOption, value: string | boolean) => {
    setEdits((e) => ({ ...e, [option.id]: value }));
    // A card's plan is static: only a form opened from a menu or the address asks again.
    if (r.card === null && (option.kind === "choice" || option.kind === "check")) ask(values());
  };
  /** Retry after a failed ask: with the values so far, once a plan of a menu's form was drawn. */
  const retry = () => { ask(r.card === null && plan() !== null ? values() : undefined); };

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await runEnd(r, values());
      endDrafts.forget(draftKey);
      if (endRequest() === r) closeEnd();
      endedToast(result);
    } catch (err) {
      if (endRequest() !== r) return;
      setError({ text: endRefusalText(err), refusal: isEndRefusal(err) });
      setBusy(false);
    }
  };
  /**
   * The button. While the plan is asked again for a changed choice, the press waits for it, and
   * then runs only if the plan and values are what was drawn when pressed; otherwise the new plan
   * is drawn, the focus stays on the button, and a second press runs it.
   */
  const confirm = () => {
    if (endRequest() !== r || !ready() || waiting()) return;
    if (!asking()) { void run(); return; }
    const n = ++presses;
    const pressed = drawnKey(plan(), values());
    setWaiting(true);
    setError(null);
    void (async () => {
      while (asking()) await latest;
      // Cancelled, closed or pressed again meanwhile: nothing runs.
      if (n !== presses || endRequest() !== r) return;
      setWaiting(false);
      if (endable() && drawnKey(plan(), values()) === pressed) await run();
    })();
  };
  const cancel = () => {
    if (endRequest() !== r || busy()) return;
    // A press still waiting for the plan never ends once cancelled.
    presses++;
    setWaiting(false);
    setBusy(true);
    endDrafts.forget(draftKey);
    cancelEnd(r).then(
      () => { if (endRequest() === r) closeEnd(); },
      (err: unknown) => { if (endRequest() !== r) return; setError({ text: et("cancelFailed", { message: messageOf(err) }), refusal: false }); setBusy(false); },
    );
  };
  onMount(() => { props.cancelRef?.(cancel); });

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
  // The dialog's title follows the shown action.
  createEffect(() => { props.onShown?.(action()); });
  return (
    <>
      {/* Above the fields: a failed ask again leaves the old plan drawn, and says so before it. */}
      <Show when={shared() === null ? planError() : null}>
        {(m) => (
          <div class="flex flex-col items-start gap-2" data-end-plan-error="">
            <p class={FORM_ERROR} role="alert">{et("planFailed", { message: m() })}</p>
            <Button emphasis="low" data-action="retry" onPress={retry}>{et("retry")}</Button>
          </div>
        )}
      </Show>
      <div class={FIELDS} data-end-fields="">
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
              {/* By id: a plan asked again keeps each field, and the focus on the one used (QA:
                  choosing "Merge commit" left the focus on the page's body). */}
              <For each={p().options.filter(drawn).map((o) => o.id)}>
                {(id) => (
                  <Show when={p().options.find((o) => o.id === id)}>
                    {(o) => <EndField option={o()} value={values()[id] ?? o().value} disabled={busy()} onChange={(v) => { edit(o(), v); }} />}
                  </Show>
                )}
              </For>
            </>
          )}
        </Match>
        <Match when={planError() === null}>
          <output class="block text-sm text-muted" data-end-loading="">{et("loading")}</output>
        </Match>
      </Switch>
      </div>
      <Show when={r.card}>
        <p class="m-0 text-xs text-muted" data-end-card="">{et("fromCard")}</p>
      </Show>
      <Show when={error()}>
        {(m) => (
          <>
            <p class={FORM_ERROR} role="alert" data-end-error="" data-refusal={m().refusal ? "" : undefined}>{m().text}</p>
            {/* A refusal the plugin explains (conflicts, a branch moved) is an outcome, nothing to investigate. */}
            <Show when={!m().refusal}><InvestigateError surface="conversation-panel" area="End conversation dialog" message={m().text} /></Show>
          </>
        )}
      </Show>
      <DialogFooter>
        <Button disabled={busy()} data-action="cancel" onPress={cancel}>{et("cancel")}</Button>
        <Button
          tone={action().danger === true ? "danger" : "primary"}
          icon={action().icon}
          disabled={!ready()}
          aria-busy={waiting() ? "true" : undefined}
          title={shared() ?? blocked() ?? undefined}
          data-action="end"
          onPress={confirm}
        >
          {busy() ? et("working") : action().title}
        </Button>
      </DialogFooter>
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
    if (found !== undefined && (card !== null || endsNow(c.state))) {
      // Always the dialog, never state/endNow.ts: a link alone must not end an `immediate` action
      // (discard) with no click on End.
      openEnd({ conversation: c.id, action: found, card });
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
