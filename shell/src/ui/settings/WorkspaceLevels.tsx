// Settings › Security › Approval levels, its workspace card (wiki: Permissions and approval levels › 4, 8): each
// level's list as this workspace has it. A workspace may **add rows** (they come first, right after
// the locked ones) and **change the state** of an inherited row (Allow · Ask · Deny), and nothing
// else: it cannot move or remove an inherited row, nor make a level. A row added here is marked
// *Added here*, a state changed here *Overridden* with **Revert**; **Revert all** puts the level
// back as the global one has it. The levels themselves are edited in the card above (ApprovalLevels.tsx).
//
// The global level is read with `settings.level` and so is the level as this workspace sees it; the
// difference between them is what the workspace changes (state/levelRules.ts `overrideOf`). What is
// edited is saved at once with `settings.saveLevelOverride`, or reverted with
// `settings.revertLevelOverride` (state/workspaceLevels.ts). Rows are kept through a save, and the
// control the person used keeps the focus (refocus.ts); the level cannot be switched while a save runs.
// When the card above saves or resets the level shown, it is read again, and nothing here is
// changed until it has answered (`stale`).

import type { Workspace } from "@bindings/Workspace";
import type { LevelOverride, LevelRule, LevelState } from "../../api/levelWire";
import { For, Show, createEffect, createSignal, on, onMount, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { RULE_KINDS, STATES, conditionOf, itemWords, overrideIsEmpty, stateHere, stateWord, withStateHere } from "../../state/levelRules";
import { DEFAULT_APPROVAL } from "../../state/pame";
import { lastLevelEdit, levelChoices, loadLevels } from "../../state/levels";
import { createWorkspaceLevelsPage } from "../../state/workspaceLevels";
import { Button, IconButton, Segmented, Select, type Choice } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { ItemRowForm } from "./ItemRowForm";
import { lv } from "./levelStrings";
import { LV_ITEM, LV_ITEM_CODE, LV_RULE, LV_RULES, LV_WORDS, TAG, TAG_QUIET, WL_LEVEL } from "./levelsLook";
import { CARD } from "./look";
import { createRefocus } from "./refocus";

const STATE_CHOICES: Choice[] = STATES.map((s) => ({ value: s, label: stateWord(s) }));
const KIND_CHOICES: Choice[] = RULE_KINDS.map((k) => ({ value: k.kind, label: k.kind }));
const isState = (v: string): v is LevelState => (STATES as readonly string[]).includes(v);

/** `change` with the row added here at `index` set to `state`. */
const withAddedState = (change: LevelOverride, index: number, state: LevelState): LevelOverride => ({
  ...change,
  added: change.added.map((r, j) => (j === index ? { ...r, state } : r)),
});

/** `change` without the row added here at `index`. */
const withoutAdded = (change: LevelOverride, index: number): LevelOverride => ({
  ...change,
  added: change.added.filter((_, j) => j !== index),
});

export function WorkspaceLevels(props: { workspace: Workspace }) {
  const page = createWorkspaceLevelsPage(DEFAULT_APPROVAL, {
    read: (level, workspace) => connection.request("settings.level", workspace === undefined ? { level } : { level, workspace }),
    saveOverride: (workspace, change) => connection.request("settings.saveLevelOverride", { workspace, change }),
    revertOverride: (workspace, level) => connection.request("settings.revertLevelOverride", { workspace, level }),
    messageOf,
  });
  const s = page.state;
  onMount(() => { void loadLevels(); });
  createEffect(on(() => props.workspace.slug, (slug) => { page.open(s.level, slug); }));
  // The card above saved or reset a level: when it is the one shown, its rows are read again.
  createEffect(on(lastLevelEdit, (edit) => { if (edit !== null) page.globalChanged(edit.level); }, { defer: true }));
  /** No change is made while one is saved, nor on a global level being read again. */
  const locked = () => s.busy || s.stale;
  let card: HTMLElement | undefined;
  const refocus = createRefocus(() => s.busy, () => card);
  const save = (next: LevelOverride) => { refocus(); return page.save(next); };

  const options = (): Choice[] => levelChoices().map((l) => ({ value: l.id, label: l.name }));
  const dirty = () => s.change !== null && !overrideIsEmpty(s.change);

  return (
    <section ref={card} class={CARD} aria-labelledby="ws-levels-h" aria-busy={s.global === null || locked()} id="workspace-levels" data-part="workspace-levels">
      <div>
        <h2 id="ws-levels-h">{lv("ws.title", { workspace: props.workspace.name })}</h2>
        <p class="text-xs text-muted">{lv("ws.intro", { workspace: props.workspace.name })}</p>
      </div>
      <div class="flex flex-wrap items-end gap-2">
        <Select label={lv("ws.level")} value={s.level} options={options()} disabled={s.busy} data-field="workspace-level" onChange={(v) => { page.open(v, props.workspace.slug); }} />
        <Show when={dirty()}>
          <Button disabled={locked()} data-action="revert-all" onPress={() => { void save({ level: s.level, added: [], states: [] }); }}>
            {lv("ws.revertAll")}
          </Button>
        </Show>
      </div>
      <Show when={s.error}>
        {(m) => (
          <div class={NOTICE_BAD} role="alert" data-view-error="workspace-levels">
            {m()}
            {" "}<InvestigateError surface="settings" area="Workspace: approval levels" message={m()} />
            {/* A read that failed leaves the rows locked (or unread): it can be asked again. */}
            <Show when={s.stale || s.global === null}>
              {" "}
              <Button size="small" data-action="retry-read" onPress={() => { page.retry(); }}>{lv("ws.retry")}</Button>
            </Show>
          </div>
        )}
      </Show>
      <Show when={s.global} fallback={<Show when={s.error === null}><output class={LOADING_LINE}>{lv("ws.loading")}</output></Show>}>
        {(base) => (
          <Show when={s.change}>
            {(c) => (
              <div class={WL_LEVEL} data-level={base().id}>
                <ul class={LV_RULES} aria-label={lv("ws.rows", { level: base().name, workspace: props.workspace.name })}>
                  <For each={c().added}>
                    {(rule, i) => (
                      <li class={LV_RULE} data-row="added" data-rule-item={rule.item}>
                        <Item rule={rule} tag={<span class={TAG}>{lv("ws.addedHere")}</span>} />
                        <span />
                        <Segmented
                          label={lv("ws.rowState", { item: rule.item })}
                          value={rule.state}
                          options={STATE_CHOICES}
                          disabled={locked()}
                          onChange={(v) => {
                            if (isState(v)) void save(withAddedState(c(), i(), v));
                          }}
                        />
                        <IconButton
                          icon="trash-2"
                          size="small"
                          label={lv("ws.removeAdded", { item: rule.item })}
                          disabled={locked()}
                          data-action="remove-added"
                          onPress={() => { void save(withoutAdded(c(), i())); }}
                        />
                      </li>
                    )}
                  </For>
                  <For each={base().rules}>
                    {(rule) => {
                      const here = () => stateHere(c(), rule);
                      const overridden = () => here() !== rule.state;
                      return (
                        <li class={LV_RULE} data-row="inherited" data-rule-item={rule.item}>
                          <Item rule={rule} tag={overridden() ? <span class={TAG}>{lv("ws.overridden")}</span> : <span class={TAG_QUIET}>{lv("ws.inherited")}</span>} />
                          <span />
                          <Segmented
                            label={lv("ws.rowState", { item: rule.item })}
                            value={here()}
                            options={STATE_CHOICES}
                            disabled={locked()}
                            onChange={(v) => { if (isState(v)) void save(withStateHere(c(), rule, v)); }}
                          />
                          <Show when={overridden()} fallback={<span />}>
                            <Button size="small" disabled={locked()} data-action="revert-row" aria-label={lv("ws.revertLabel", { item: rule.item })} onPress={() => { void save(withStateHere(c(), rule, rule.state)); }}>
                              {lv("ws.revert")}
                            </Button>
                          </Show>
                        </li>
                      );
                    }}
                  </For>
                  <li class={LV_RULE} data-row="everything-else">
                    <span class={LV_ITEM}>
                      <span class={LV_ITEM_CODE}>{lv("else.name")}</span>
                      <span class={LV_WORDS}>{lv("else.words")}</span>
                    </span>
                    <Show when={c().everythingElse !== undefined} fallback={<span class={TAG_QUIET}>{lv("ws.inherited")}</span>}><span class={TAG}>{lv("ws.overridden")}</span></Show>
                    <Segmented
                      label={lv("ws.elseState")}
                      value={c().everythingElse ?? base().everythingElse}
                      options={STATE_CHOICES}
                      disabled={locked()}
                      onChange={(v) => {
                        if (!isState(v)) return;
                        const next: LevelOverride = { ...c() };
                        if (v === base().everythingElse) delete next.everythingElse;
                        else next.everythingElse = v;
                        void save(next);
                      }}
                    />
                  </li>
                </ul>
                <AddHere busy={locked()} added={c().added} onAdd={(rule) => save({ ...c(), added: [rule, ...c().added] })} />
              </div>
            )}
          </Show>
        )}
      </Show>
    </section>
  );
}

/** A row's item, its words and its size condition, with its mark. */
function Item(props: { rule: LevelRule; tag: JSX.Element }) {
  const words = () => {
    const words = itemWords(props.rule.item);
    const when = conditionOf(props.rule);
    return when === "any" ? words : lv("ws.wordsWhen", { words, condition: lv(`ws.when.${when}`) });
  };
  return (
    <span class={LV_ITEM}>
      <span class="flex flex-wrap items-center gap-2">
        <span class={LV_ITEM_CODE}>{props.rule.item}</span>
        {props.tag}
      </span>
      <span class={LV_WORDS}>{words()}</span>
    </span>
  );
}

/** Add a row here: it comes first, so it is answered before the inherited rows. */
function AddHere(props: { busy: boolean; added: readonly LevelRule[]; onAdd: (rule: LevelRule) => Promise<boolean> }) {
  const [state, setState] = createSignal<LevelState>("ask");
  return (
    <ItemRowForm
      label={lv("ws.add")}
      kinds={KIND_CHOICES}
      busy={props.busy}
      data-part="add-here"
      data-action="add-here"
      control={<Segmented label={lv("ws.addState")} value={state()} options={STATE_CHOICES} disabled={props.busy} onChange={(v) => { if (isState(v)) setState(v); }} />}
      taken={(item) => (props.added.some((r) => r.item === item) ? lv("ws.taken", { item }) : null)}
      onAdd={(item) => props.onAdd({ item, state: state() })}
    />
  );
}
