// A level's rules, as one table (wiki: Permissions and approval levels › 8, Settings › Security ›
// Approval levels): the rules in order (first match wins, after the page's locked rows and Always
// deny, drawn above the levels), each
// with its item and words, its size condition, Allow · Ask · Deny, "once a turn" on an Ask, and
// Move up, Move down and Remove; **Everything else** at the bottom; **Add rule** (a kind, then a
// value or a glob: the new row goes above the first rule that would hide it) and **Try it** (an act,
// whose answering row is marked). A rule that can never match says so, from the server's reading
// (`neverUsed`). Every change calls `onChange` with the whole new level: the page saves at once.
//
// Rows are moved by dragging their handle with a mouse or a pen (rowDrag.ts), or with the two buttons
// on each row: the same on a keyboard and a phone.

import type { LevelEntry, LevelRule, LevelScope, LevelState, Matched, NeverUsed, SizeCondition, Verdict } from "../../api/levelWire";
import { Index, Show, createEffect, createMemo, createSignal, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import {
  RULE_KINDS, SIZE_CONDITIONS, STATES, changeRule, conditionOf, conditionWord, itemWords, kindWords, moveRule,
  ruleItem, stateWord, withRule, withoutRule,
} from "../../state/levelRules";
import { createRefocus, type FocusPick } from "./refocus";
import { formDraft, type FormPlace } from "./formDrafts";
import { levelForm } from "./levelKept";
import { matchedName, neverUsedNote, type RowLists } from "./levelRowNames";
import { lv, lvAround } from "./levelStrings";
import { Button, Checkbox, IconButton, Segmented, Select, TextField, type Choice } from "../lib";
import { dropTarget } from "../lib/listOrder";
import { createRowDrag } from "../lib/rowDrag";
import {
  LV_ANSWER, LV_BUTTONS, LV_HANDLE, LV_FORM, LV_FORM_END, LV_FORM_TAIL, LV_HIT, LV_ITEM, LV_ITEM_CODE, LV_ITEM_NAME, LV_NEVER, LV_RULE, LV_RULES,
  LV_RULE_FIXED, LV_STATE, LV_TRY, LV_WORDS,
} from "./levelsLook";

const STATE_CHOICES: Choice[] = STATES.map((s) => ({ value: s, label: stateWord(s) }));
const CONDITION_CHOICES: Choice[] = SIZE_CONDITIONS.map((c) => ({ value: c, label: conditionWord(c) }));
const KIND_CHOICES: Choice[] = RULE_KINDS.map((k) => ({ value: k.kind, label: kindWords(k.kind) }));

const isState = (v: string): v is LevelState => (STATES as readonly string[]).includes(v);
const isCondition = (v: string): v is SizeCondition => (SIZE_CONDITIONS as readonly string[]).includes(v);
/** A kept kind still offered, else the first one. */
export const kindOr = (v: string): string => (RULE_KINDS.some((k) => k.kind === v) ? v : "program");
/** The workspace of a level scope; null: the template. */
const workspaceOf = (scope: LevelScope): string | null => (scope === "template" ? null : scope.workspace);

export function LevelRules(props: {
  level: LevelEntry;
  neverUsed: readonly NeverUsed[];
  busy: boolean;
  /** Whose level it is: **Try it** asks there, that scope's Always deny list included. */
  scope: LevelScope;
  /** The scope's Always deny list, to name the item a Try it answer or a "Never used" note points at. */
  alwaysDeny: readonly string[];
  onChange: (next: LevelEntry) => void;
  /** The row **Try it** marks, for the page to mark a locked or Always deny row it draws. */
  onHit?: (m: Matched | null) => void;
}) {
  const [hit, setHitHere] = createSignal<Matched | null>(null);
  const setHit = (m: Matched | null) => { setHitHere(m); props.onHit?.(m); };
  const isHit = (m: Matched) => {
    const h = hit();
    if (h === null || h.row !== m.row) return false;
    return h.row === "everything-else" || (m.row !== "everything-else" && h.index === m.index);
  };
  const rules = () => props.level.rules;
  let list: HTMLUListElement | undefined;
  // Rows are drawn by place (`<Index>`), so a saved level, read again as new objects, keeps them and
  // the pressed control; a control the save disabled may still have lost the focus to the page, and a
  // moved rule's buttons are on another row: once the save is over, the focus goes there (refocus.ts).
  const refocus = createRefocus(() => props.busy, () => list);
  /** Saves `next`; the control that made the change, or `focus`'s, is focused again afterwards. */
  const set = (next: LevelRule[], focus?: FocusPick) => {
    refocus(focus);
    setHit(null);
    props.onChange({ ...props.level, rules: next });
  };
  /** Moves rule `from` to `to`, keeping the focus on its Move button (the other one at an end). */
  const move = (from: number, to: number, action: "move-up" | "move-down") => {
    set(moveRule(rules(), from, to), () => {
      const row = list?.querySelector(`[data-row="rule"][data-index="${String(to)}"]`);
      const same = row?.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
      if (same?.disabled === false) return same;
      const other = action === "move-up" ? "move-down" : "move-up";
      return row?.querySelector(`[data-action="${other}"]`);
    });
  };
  // A rule is dragged by its handle: the key of a row is its place in the list, and a drop says the
  // place it ends at. The two buttons on each row do the same from a keyboard.
  const drag = createRowDrag({
    enabled: () => !props.busy,
    moving: (key) => [key],
    target: (keys, over, side) => dropTarget([rules().map((_, i) => String(i))], keys, over, side, false),
    drop: (keys, to) => { set(moveRule(rules(), Number(keys[0]), to.index)); },
    item: '[data-row="rule"]',
    pressable: (e) => e.target instanceof Element && e.target.closest("[data-drag-handle]") !== null,
  });

  return (
    <div class="flex flex-col gap-3" data-part="level-rules" data-level={props.level.id}>
      <ul ref={list} class={LV_RULES} aria-label={lv("rules.label", { level: props.level.name })} {...drag.handlers}>
        <Index each={rules()}>
          {(rule, i) => (
            <li class={isHit({ row: "rule", index: i }) ? `${LV_RULE} ${LV_HIT}` : LV_RULE} data-row="rule" data-index={i} data-key={String(i)} data-rule-item={rule().item}>
              <span class={LV_ITEM}>
                <span class="flex items-baseline gap-2">
                  <span class={LV_HANDLE} data-drag-handle="" aria-hidden="true" title={lv("rule.drag")}>⋮⋮</span>
                  <span class={LV_ITEM_NAME}>{itemWords(rule().item)}</span>
                </span>
                <span class={LV_ITEM_CODE}>{rule().item}</span>
                <Show when={neverUsedNote(props.level, props.neverUsed, i, { alwaysDeny: props.alwaysDeny, locked: props.level.locked })}>
                  {(note) => <p class={LV_NEVER} data-part="never-used">{note()}</p>}
                </Show>
              </span>
              <Select
                aria-label={lv("rule.size", { item: rule().item })}
                value={conditionOf(rule())}
                options={CONDITION_CHOICES}
                disabled={props.busy}
                onChange={(v) => { if (isCondition(v)) set(changeRule(rules(), i, { size: v })); }}
              />
              <span class={LV_STATE}>
                <Segmented
                  label={lv("rule.state", { item: rule().item })}
                  value={rule().state}
                  options={STATE_CHOICES}
                  disabled={props.busy}
                  data-part="rule-state"
                  onChange={(v) => { if (isState(v)) set(changeRule(rules(), i, { state: v })); }}
                />
                <Show when={rule().state === "ask"}>
                  <Checkbox
                    label={lv("rule.onceATurn")}
                    checked={rule().onceATurn === true}
                    disabled={props.busy}
                    onChange={(checked) => { set(changeRule(rules(), i, { onceATurn: checked })); }}
                  />
                </Show>
              </span>
              <span class={LV_BUTTONS}>
                <IconButton icon="arrow-up" size="small" label={lv("rule.up", { item: rule().item })} disabled={props.busy || i === 0} data-action="move-up" onPress={() => { move(i, i - 1, "move-up"); }} />
                <IconButton icon="arrow-down" size="small" label={lv("rule.down", { item: rule().item })} disabled={props.busy || i === rules().length - 1} data-action="move-down" onPress={() => { move(i, i + 1, "move-down"); }} />
                <IconButton icon="trash-2" size="small" label={lv("rule.remove", { item: rule().item })} disabled={props.busy} data-action="remove-rule" onPress={() => { set(withoutRule(rules(), i)); }} />
              </span>
            </li>
          )}
        </Index>
        <li class={isHit({ row: "everything-else" }) ? `${LV_RULE_FIXED} ${LV_HIT}` : LV_RULE_FIXED} data-row="everything-else">
          <span class={LV_ITEM}>
            <span class={LV_ITEM_NAME}>{lv("else.name")}</span>
            <span class={LV_WORDS}>{lv("else.words")}</span>
          </span>
          <span />
          <Segmented
            label={lv("else.state")}
            value={props.level.everythingElse}
            options={STATE_CHOICES}
            disabled={props.busy}
            data-part="everything-else"
            onChange={(v) => { if (isState(v)) { setHit(null); props.onChange({ ...props.level, everythingElse: v }); } }}
          />
        </li>
      </ul>
      <AddRule busy={props.busy} place={levelForm(workspaceOf(props.scope), `${props.level.id}/add-rule`)} onAdd={(rule) => { set(withRule(rules(), rule)); }} />
      <TryIt level={props.level.id} scope={props.scope} rows={{ locked: props.level.locked, rules: props.level.rules, alwaysDeny: props.alwaysDeny }} everythingElse={props.level.everythingElse} onAnswer={setHit} />
    </div>
  );
}

/** Add rule: a kind, then a value or a glob; Ask until it is changed. */
function AddRule(props: { busy: boolean; place: FormPlace; onAdd: (rule: LevelRule) => void }) {
  // Kept as typed, per level (formDrafts.ts); a kind no longer offered is the first one.
  // eslint-disable-next-line solid/reactivity -- formDraft reads the place at each get and set
  const draft = formDraft(() => props.place, { kind: "program", target: "" });
  const kind = () => kindOr(draft.get("kind"));
  const setKind = (v: string) => { draft.set("kind", v); };
  const target = () => draft.get("target");
  const setTarget = (v: string) => { draft.set("target", v); };
  const [error, setError] = createSignal<string | null>(null);
  const example = () => RULE_KINDS.find((k) => k.kind === kind())?.example ?? "";
  /** The help line around its two code elements: the star, then the example. */
  const help = (): [string, string, string] => {
    const [before, rest] = lvAround("add.help", "star");
    const [middle = "", after = ""] = rest.split("{example}");
    return [before, middle, after];
  };
  const submit = () => {
    const parsed = ruleItem(kind(), target());
    if (!parsed.ok) { setError(parsed.error); return; }
    setError(null);
    props.onAdd({ item: parsed.item, state: "ask" });
    draft.clear();
  };
  return (
    <form class={LV_FORM} novalidate data-part="add-rule" onSubmit={(e) => { e.preventDefault(); submit(); }}>
      <Select label={lv("add.kind")} value={kind()} options={KIND_CHOICES} disabled={props.busy} onChange={(v) => { setKind(v); setError(null); }} />
      <span class={LV_FORM_TAIL}>
        <TextField
          id="level-add-target"
          class="font-mono"
          aria-label={lv("add.target")}
          placeholder={example()}
          spellcheck={false}
          autocomplete="off"
          aria-invalid={error() ? "true" : undefined}
          value={target()}
          onInput={(v) => { setTarget(v); setError(null); }}
        />
        <span class={LV_FORM_END}>
          <Button type="submit" icon="plus" disabled={props.busy} data-action="add-rule">{lv("add.button")}</Button>
        </span>
      </span>
      <p class="m-0 basis-full text-xs text-muted">
        {help()[0]}<code>*</code>{help()[1]}<code>{kind()}:{example()}</code>{help()[2]}
      </p>
      <Show when={error()}>{(m) => <p class="m-0 basis-full text-xs text-bad-text" role="alert">{m()}</p>}</Show>
    </form>
  );
}

/**
 * Try it: an act (`program:bash`) and the row that answers it. The answer names a row by its place in
 * the lists, so it holds only for the lists it was asked with: when the level's rows or the Always
 * deny list change, it goes (the typed act stays), and an answer arriving for older lists, or for an
 * older press, is dropped.
 */
function TryIt(props: { level: string; scope: LevelScope; rows: RowLists; everythingElse: LevelState; onAnswer: (m: Matched | null) => void }) {
  // The act typed is kept per level (formDrafts.ts); the answer is asked again, never kept.
  // eslint-disable-next-line solid/reactivity -- formDraft reads the place at each get and set
  const draft = formDraft(() => levelForm(workspaceOf(props.scope), `${props.level}/try`), { act: "" });
  const act = () => draft.get("act");
  const setAct = (v: string) => { draft.set("act", v); };
  const [answer, setAnswer] = createSignal<Verdict | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  // By content, not identity: a saved level is read again as new objects with the same rows.
  const lists = createMemo(() => JSON.stringify([props.scope, props.level, props.rows.locked ?? [], props.rows.rules ?? [], props.rows.alwaysDeny ?? [], props.everythingElse]));
  createEffect(on(lists, () => { setAnswer(null); props.onAnswer(null); }, { defer: true }));
  /** The last press: an older one's answer, landing after it, is dropped. */
  let ticket = 0;
  const run = () => {
    const text = act().trim();
    if (text === "") { setError(lv("try.empty")); return; }
    setError(null);
    const mine = ++ticket;
    const asked = lists();
    const current = () => mine === ticket && asked === lists();
    connection.request("settings.tryLevel", { scope: props.scope, level: props.level, act: text }).then(
      (v) => { if (current()) { setAnswer(v); props.onAnswer(v.matched); } },
      (err: unknown) => { if (current()) { setAnswer(null); props.onAnswer(null); setError(messageOf(err)); } },
    );
  };
  return (
    <form class={LV_TRY} novalidate data-part="try-it" onSubmit={(e) => { e.preventDefault(); run(); }}>
      <TextField
        id="level-try-act"
        class="font-mono"
        label={lv("try.label")}
        placeholder="program:bash"
        spellcheck={false}
        autocomplete="off"
        aria-invalid={error() ? "true" : undefined}
        value={act()}
        onInput={(v) => { setAct(v); setError(null); }}
      />
      <Button type="submit" data-action="try-level">{lv("try.button")}</Button>
      <Show when={answer()}>
        {(v) => (
          <output class={`${LV_ANSWER} block basis-full`} data-part="try-answer">
            {(() => {
              const [before, after] = lvAround("try.answer", "state", { once: v().onceATurn ? lv("try.once") : "", row: matchedName(v().matched, props.rows) });
              return <>{before}<b>{stateWord(v().state)}</b>{after}</>;
            })()}
          </output>
        )}
      </Show>
      <Show when={error()}>{(m) => <><p class="m-0 basis-full text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="settings" area="Approval level rules: try it" message={m()} details={{ Level: props.level }} /></>}</Show>
    </form>
  );
}
