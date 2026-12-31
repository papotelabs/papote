// Settings › Prepared conversations (`/settings/prepared-conversations?ws=<ws>`; wiki: Prepared
// conversations › Settings › Prepared conversations; mockup generic/prepared-conversations-settings.html
// and -edit.html): the presets of the workspace the page is open on, the person's own first, then
// each plugin's, with a show/hide switch, Edit, Delete (own) or Reset (a plugin's they changed), and
// a flag when the setup names what the workspace lacks; the changes of presets no plugin ships now,
// dimmed; each place's "Show the wand button" switch; and the editor, in place of the list.
//
// The list is preparedPresets.ts's (`prepared.list`, asked again on each change of the person's
// presets or the workspace's plugins); each write answers the whole list, which replaces it.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetEdit } from "@bindings/PresetEdit";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { pluginList, usePlugins } from "../../state/plugins";
import { NEW_MENU_PLACE, OWN, placesOfPreset } from "../../state/preparedMenu";
import { askPresetsAgain, takeList, usePresetList } from "../../state/preparedPresets";
import {
  editOf, exampleEdit, groupPresets, hiddenEdit, matchesFilter, placeCounts, placeLabel, placeNamesOf, placesOf, wandEdit, wandPlaces,
  type PresetFilter, type PresetForm,
} from "../../state/preparedSettings";
import { testStart } from "../../state/preparedStart";
import { pst } from "../../state/preparedSettingsStrings";
import { Button, Chip, SwitchControl } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { PAGE_HEAD, PAGE_TITLE, SETTINGS_MAIN } from "./look";
import { PreparedEditor } from "./PreparedEditor";
import { GoneRow, PresetRow } from "./PreparedRow";
import {
  PC_CHIPS, PC_ERR, PC_GROUP, PC_GROUP_NAME, PC_LIST, PC_NOTE, PC_SPACER, PC_WAND_CARD, PC_WAND_ROW,
} from "./preparedLook";
import { ScopeBadge } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { WorkspaceScope } from "./WorkspaceScope";

/** Which preset the editor holds: a preset's id, or a new one of the person's own. */
type Editing = { id: string } | { id: null };
/**
 * The removal the person is asked to confirm: the preset as they read it in the question, and
 * `was`, the whole entry then (an id can be taken again), which it must still be when confirmed.
 */
type Asking = { kind: "delete" | "forget"; id: string; title: string; plugin: string; was: string };

export function PreparedConversations(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  const list = usePresetList(() => ws().slug);
  const plugins = usePlugins(() => ws().slug);
  const presets = () => list()?.presets ?? [];
  const pluginName = (id: string) => pluginList(plugins().data).find((p) => p.id === id)?.name ?? id;
  const names = createMemo(() => placeNamesOf(plugins().data));
  const label = (place: string) => placeLabel(place, names());

  // The workspace's own options, as the New-conversation form gets them: the editor's lists and checks.
  const [options, setOptions] = createSignal<ChoiceOptions | null>(null);
  const [optionsError, setOptionsError] = createSignal<string | null>(null);
  createEffect(on(() => ws().slug, (workspace) => {
    let live = true;
    onCleanup(() => { live = false; });
    // The last workspace's options go first: the editor never checks against them.
    setOptions(null);
    setOptionsError(null);
    connection.request("conversation.choices", { workspace }).then(
      (o) => { if (live) { setOptions(o); setOptionsError(null); } },
      (err: unknown) => { if (live) setOptionsError(messageOf(err)); },
    );
  }));

  const [editing, setEditing] = createSignal<Editing | null>(null);
  const [filter, setFilter] = createSignal<PresetFilter>({ kind: "all" });
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Why the editor closed on its own (its preset went away meanwhile). */
  const [notice, setNotice] = createSignal<string | null>(null);
  const [asking, setAsking] = createSignal<Asking | null>(null);
  // Another workspace picked: its own list, from the top.
  createEffect(on(() => ws().slug, () => { setEditing(null); setFilter({ kind: "all" }); setError(null); setNotice(null); setAsking(null); }, { defer: true }));

  let heading: HTMLHeadingElement | undefined;
  const backToList = () => {
    setEditing(null);
    setError(null);
    queueMicrotask(() => { heading?.focus(); });
  };

  /** Runs one write; its answer replaces the list. True when it went through. */
  const write = async (call: (workspace: string) => Promise<PreparedListResult>): Promise<boolean> => {
    if (busy()) return false;
    const workspace = ws().slug;
    setBusy(true);
    setError(null);
    try {
      takeList(workspace, await call(workspace));
      return true;
    } catch (err) {
      setError(messageOf(err));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const set = (edits: PresetEdit[]) => write((workspace) => connection.request("prepared.set", { workspace, presets: edits }));
  const reset = (id: string) => write((workspace) => connection.request("prepared.reset", { workspace, ids: [id] }));
  const remove = (id: string) => write((workspace) => connection.request("prepared.delete", { workspace, ids: [id] }));

  const edited = (): PreparedPreset | null => {
    const e = editing();
    return e === null || e.id === null ? null : (presets().find((p) => p.id === e.id) ?? null);
  };
  // The preset being edited left the list (deleted or reset in another window, its plugin
  // removed): back to the list, saying so, rather than an editor waiting for it.
  createEffect(() => {
    const e = editing();
    if (e === null || e.id === null || list() === undefined || edited() !== null) return;
    backToList();
    setNotice(pst("edit.gone"));
  });
  const edit = (id: string | null) => { setError(null); setNotice(null); setEditing({ id }); };
  const save = async (form: PresetForm) => {
    if (await set([editOf(edited(), form)])) backToList();
  };

  const shown = createMemo(() => presets().filter((p) => matchesFilter(p, filter())));
  const groups = createMemo(() => groupPresets(shown()));
  const hiddenCount = () => presets().filter((p) => p.hidden).length;
  /** The plugins' sentence goes under the first plugin's group only; it names Reset only when one shows. */
  const firstPluginGroup = () => groups().find((g) => g.key !== OWN)?.key;
  const pluginNote = () => pst("group.plugin.note", { workspace: ws().name })
    + (presets().some((p) => p.plugin !== OWN && p.edited) ? pst("group.plugin.reset") : "")
    + pst("group.plugin.env");
  /** The entry a question is about as it is now: a preset to delete, or a gone one's changes to forget. */
  const entryNow = (a: Asking): unknown => (a.kind === "delete" ? presets().find((p) => p.id === a.id) : list()?.gone.find((g) => g.id === a.id));
  const ask = (kind: Asking["kind"], entry: { id: string }, title: string, plugin: string) => {
    setAsking({ kind, id: entry.id, title, plugin, was: JSON.stringify(entry) });
  };
  /** Whether what the person was asked about is still there, unchanged. */
  const stillAsked = (a: Asking) => { const now = entryNow(a); return now !== undefined && JSON.stringify(now) === a.was; };
  // It went or changed while the question was open (another window, a plugin): the question goes,
  // so a Delete never removes what took its id since.
  createEffect(() => {
    const a = asking();
    if (a !== null && list() !== undefined && !stillAsked(a)) setAsking(null);
  });
  /** Removes what the person confirmed: the entry they were asked about, never whatever holds its id now. */
  const confirmRemove = () => {
    const a = asking();
    setAsking(null);
    if (a === null || !stillAsked(a)) return;
    // Its row goes with it: focus goes back to the page's heading rather than nowhere.
    void remove(a.id).then((ok) => { if (ok) queueMicrotask(() => { heading?.focus(); }); });
  };
  const isFilter = (f: PresetFilter) => {
    const now = filter();
    return now.kind === f.kind && (now.kind !== "place" || (f.kind === "place" && f.place === now.place));
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="prepared-conversations">
      <Show
        when={editing()}
        fallback={
          <>
            <div class={PAGE_HEAD}>
              <div class={PAGE_TITLE}>
                <h1 ref={heading} tabindex="-1">{pageLabel("workspace/prepared-conversations")}</h1>
                <ScopeBadge scope="workspace" workspace={ws().name} />
                <WorkspaceScope workspace={ws()} />
                <span class={PC_SPACER} />
                <Button tone="primary" icon="plus" disabled={list() === undefined} data-action="preset-add" onPress={() => { edit(null); }}>
                  {pst("add")}
                </Button>
              </div>
              <p><b>{pst("intro.scope", { workspace: ws().name })}</b></p>
              <p>{pst("intro.what")}</p>
            </div>

            <Show when={presets().length > 0}>
              <fieldset class={`m-0 min-inline-0 border-0 p-0 ${PC_CHIPS}`} aria-label={pst("filter.label")} data-part="preset-filter">
                <Chip selected={isFilter({ kind: "all" })} label={pst("filter.all", { count: presets().length })} onPress={() => setFilter({ kind: "all" })} />
                <For each={placeCounts(presets())}>
                  {(p) => (
                    <Chip
                      selected={isFilter({ kind: "place", place: p.place })}
                      label={pst("filter.place", { place: label(p.place), count: p.count })}
                      title={p.place}
                      data-filter-place={p.place}
                      onPress={() => setFilter({ kind: "place", place: p.place })}
                    />
                  )}
                </For>
                <Show when={hiddenCount() > 0}>
                  <Chip selected={isFilter({ kind: "hidden" })} label={pst("filter.hidden", { count: hiddenCount() })} onPress={() => setFilter({ kind: "hidden" })} />
                </Show>
              </fieldset>
            </Show>
            <Show when={error()}>{(m) => <><p class={PC_ERR} role="alert" data-save-error="">{pst("busy.error", { message: m() })}</p><InvestigateError surface="settings" area="Prepared conversations" message={pst("busy.error", { message: m() })} /></>}</Show>
            <Show when={notice()}>{(m) => <output class={`${PC_NOTE} block`} data-part="preset-gone">{m()}</output>}</Show>

            <section class={PC_LIST} aria-label={pst("list.label", { workspace: ws().name })} aria-busy={busy()}>
              <Switch>
                <Match when={list() === undefined}>
                  <output class={LOADING_LINE}>{pst("loading")}</output>
                </Match>
                <Match when={list()?.error != null && presets().length === 0}>
                  <div class={NOTICE_BAD} role="alert" data-view-error="prepared-presets">
                    {pst("error", { message: list()?.error ?? "" })}{" "}
                    <Button onPress={() => { askPresetsAgain(ws().slug); }}>{pst("retry")}</Button>
                    <InvestigateError surface="settings" area="Prepared conversations" message={pst("error", { message: list()?.error ?? "" })} details={{ Workspace: ws().slug }} />
                  </div>
                </Match>
                <Match when={presets().length === 0 && (list()?.gone.length ?? 0) === 0}>
                  <div class="flex flex-col items-start gap-3 p-4" data-part="preset-empty">
                    <p class="m-0 text-sm text-muted">{pst("empty", { workspace: ws().name })}</p>
                    <Button data-action="preset-example" disabled={busy()} onPress={() => { void set([exampleEdit()]); }}>{pst("example")}</Button>
                  </div>
                </Match>
                <Match when={true}>
                  <Show when={shown().length === 0 && presets().length > 0}>
                    <p class="p-4 text-sm text-muted">{pst("filter.none")}</p>
                  </Show>
                  <For each={groups()}>
                    {(group) => (
                      <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={group.key === OWN ? pst("group.own", { workspace: ws().name }) : pluginName(group.key)} data-preset-group={group.key}>
                        <div class={PC_GROUP}>
                          <b class={PC_GROUP_NAME}>{group.key === OWN ? pst("group.own", { workspace: ws().name }) : pluginName(group.key)}</b>
                          <Show when={group.key === OWN || group.key === firstPluginGroup()}>
                            <span data-part="group-note">{group.key === OWN ? pst("group.own.note", { workspace: ws().name }) : pluginNote()}</span>
                          </Show>
                        </div>
                        <For each={group.presets}>
                          {(preset) => (
                            <PresetRow
                              preset={preset}
                              pluginName={preset.plugin === OWN ? null : pluginName(preset.plugin)}
                              placeNames={placesOfPreset(preset).map(label)}
                              options={options()}
                              busy={busy()}
                              onShow={(on) => { void set([hiddenEdit(preset, !on)]); }}
                              onEdit={() => { edit(preset.id); }}
                              onDelete={() => { ask("delete", preset, preset.title, ""); }}
                              onReset={() => { void reset(preset.id); }}
                            />
                          )}
                        </For>
                      </fieldset>
                    )}
                  </For>
                  <Show when={filter().kind === "all" && (list()?.gone.length ?? 0) > 0}>
                    <fieldset class="m-0 min-inline-0 border-0 p-0" aria-label={pst("group.gone")} data-preset-group="gone">
                      <div class={PC_GROUP}>
                        <b class={PC_GROUP_NAME}>{pst("group.gone")}</b>
                        <span>{pst("group.gone.note")}</span>
                      </div>
                      <For each={list()?.gone ?? []}>
                        {(gone) => (
                          <GoneRow
                            gone={gone}
                            busy={busy()}
                            onForget={() => { ask("forget", gone, gone.change.title ?? gone.id, gone.id.split(".")[0] ?? gone.id); }}
                          />
                        )}
                      </For>
                    </fieldset>
                  </Show>
                </Match>
              </Switch>
            </section>

            <WandSwitches
              places={wandPlaces(presets(), list()?.wandHidden ?? [])}
              hidden={list()?.wandHidden ?? []}
              busy={busy()}
              label={label}
              onChange={(place, on) => { void set([wandEdit(place, on)]); }}
            />
            <Confirm
              open={asking() !== null}
              tone="danger"
              title={pst(asking()?.kind === "forget" ? "forget.title" : "delete.title", { title: asking()?.title ?? "" })}
              text={pst(asking()?.kind === "forget" ? "forget.text" : "delete.text", { workspace: ws().name, plugin: asking()?.plugin ?? "" })}
              confirmLabel={pst(asking()?.kind === "forget" ? "forget.do" : "delete.do")}
              data-node="preset-remove"
              onConfirm={confirmRemove}
              onClose={() => { setAsking(null); }}
            />
          </>
        }
      >
        {(e) => (
          <Show when={e().id === null || edited() !== null} fallback={<output class={LOADING_LINE}>{pst("loading")}</output>}>
            <PreparedEditor
              preset={edited()}
              workspace={ws()}
              places={placesOf(plugins().data, presets(), edited()?.plugin === OWN ? (edited()?.places ?? []) : [])}
              pluginName={(() => { const p = edited(); return p === null || p.plugin === OWN ? null : pluginName(p.plugin); })()}
              options={options()}
              optionsError={optionsError()}
              busy={busy()}
              error={error()}
              onSave={(form) => { void save(form); }}
              onReset={() => { const p = edited(); if (p !== null) void reset(p.id).then((ok) => { if (ok) backToList(); }); }}
              onCancel={backToList}
              onTest={(form, preset) => { testStart(ws().slug, form, preset); }}
            />
          </Show>
        )}
      </Show>
    </div>
  );
}

/** Each place's "Show the wand button" switch (wiki: The person's presets › What can be changed). */
function WandSwitches(props: {
  places: string[];
  hidden: readonly string[];
  busy: boolean;
  /** A place in words. */
  label: (place: string) => string;
  onChange: (place: string, shown: boolean) => void;
}) {
  return (
    <section class={PC_WAND_CARD} aria-labelledby="pc-wand-title" data-part="wand-switches">
      <h2 id="pc-wand-title">{pst("wand.title")}</h2>
      <p class={PC_NOTE}>{pst("wand.intro")}</p>
      <Show when={props.places.length > 0} fallback={<p class={PC_NOTE}>{pst("wand.none")}</p>}>
        <For each={props.places}>
          {(place) => (
            <div class={PC_WAND_ROW} data-wand-place={place}>
              <span title={place}>{props.label(place)}</span>
              <SwitchControl
                label={place === NEW_MENU_PLACE ? pst("wand.switch.newmenu") : pst("wand.switch", { place: props.label(place) })}
                labelHidden
                checked={!props.hidden.includes(place)}
                disabled={props.busy}
                data-action="wand-switch"
                onChange={(on) => { props.onChange(place, on); }}
              />
            </div>
          )}
        </For>
      </Show>
    </section>
  );
}
