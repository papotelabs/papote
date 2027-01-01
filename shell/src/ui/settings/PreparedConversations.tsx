// Settings › Prepared conversations (`/settings/prepared-conversations?ws=<ws>`; wiki: Prepared
// conversations › Screens › 4): the presets of the workspace the page is open on, the person's own
// first, then each plugin's, each with a badge per place and its Variables, a show/hide switch,
// Edit, Delete (own) or Reset (a plugin's they changed), and a flag when the setup names what the
// workspace lacks; the changes of presets no plugin ships now, dimmed; each place's switch (the
// wand's; the New menu's ▾ part); the empty state with "Start from an example"; and the editor, in
// place of the list, opened from a row, from New, from the example, or from the Start dialog's
// "Edit this prepared conversation" (preparedDialog.ts `takePresetEdit`). The open editor is in the
// address (`?preset=<id>` or `new`), its unsaved form and the list's filter are kept (preparedKept.ts).
//
// The list is preparedPresets.ts's (`prepared.list`, asked again on each change of the person's
// presets or the workspace's plugins); each write answers the whole list, which replaces it.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedListResult } from "@bindings/PreparedListResult";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetEdit } from "@bindings/PresetEdit";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { pluginList, usePlugins } from "../../state/plugins";
import { presetEditRequest, takePresetEdit } from "../../state/preparedDialog";
import { exampleForm } from "../../state/preparedExample";
import { editOf, type PresetForm } from "../../state/preparedForm";
import { OWN } from "../../state/preparedMenu";
import { askPresetsAgain, takeList, usePresetList } from "../../state/preparedPresets";
import {
  groupPresets, hiddenEdit, matchesFilter, placeLabel, placeNamesOf, placesOf, wandEdit, wandPlaces, type PresetFilter,
} from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Button } from "../lib";
import { Confirm } from "../lib/feedback/Feedback";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { PAGE_HEAD, PAGE_TITLE, SETTINGS_MAIN } from "./look";
import { PreparedEditor } from "./PreparedEditor";
import { PresetFilters, PresetsEmpty, WandSwitches } from "./PreparedListParts";
import { GoneRow, PresetRow } from "./PreparedRow";
import { PC_ERR, PC_GROUP, PC_GROUP_NAME, PC_LIST, PC_NOTE, PC_SPACER } from "./preparedLook";
import { ScopeBadge } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { WorkspaceScope } from "./WorkspaceScope";
import { showParam, useKeptParam } from "./keptPlace";
import { NEW_PRESET, PRESET_PARAM, draftIdOf, presetDrafts, presetFilter, presetShown } from "./preparedKept";

/** Which preset the editor holds: a preset's id, or null for a new one of the person's own. */
interface Editing { id: string | null }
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

  // The open editor is the address's (`?preset=<id>` or `new`), brought back when the page opens again.
  const shownParam = useKeptParam(PRESET_PARAM, presetShown, () => ws().slug);
  const editing = createMemo((): Editing | null => {
    const p = shownParam();
    return p === null || p === "" ? null : { id: p === NEW_PRESET ? null : p };
  }, undefined, { equals: (a, b) => a?.id === b?.id });
  /** The example's form, while the new editor opened from it is on screen: Cancel asks nothing until it is changed. */
  const [started, setStarted] = createSignal<PresetForm | undefined>(undefined);
  const draftId = () => { const e = editing(); return e === null ? null : draftIdOf(ws().slug, e.id); };
  const keptFilter = () => presetFilter.get(ws().slug);
  /** The kept filter, or all when it names a place no preset shows at now. */
  const filter = (): PresetFilter => {
    const f = keptFilter();
    return f.kind !== "place" || list() === undefined || presets().some((p) => matchesFilter(p, f)) ? f : { kind: "all" };
  };
  const setFilter = (f: PresetFilter) => { presetFilter.set(ws().slug, f); };
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Why the editor closed on its own (its preset went away meanwhile). */
  const [notice, setNotice] = createSignal<string | null>(null);
  const [asking, setAsking] = createSignal<Asking | null>(null);
  /** Counts the workspaces the page was on: a write's answer acts on the page only while it is the one it was sent from. */
  let shownFor = 0;
  // Another workspace picked: its own list, from the top, no write of the last one pending here.
  createEffect(on(() => ws().slug, () => {
    shownFor += 1;
    setError(null); setNotice(null); setAsking(null); setBusy(false);
  }, { defer: true }));
  /** The open editor's way out, asking first when it holds changes (PreparedEditor `registerLeave`). */
  let leaveEditor: ((then: () => void) => void) | null = null;

  let heading: HTMLHeadingElement | undefined;
  /** Closes the editor, its draft dropped (saved, cancelled, or its preset gone); `replace`: not the person's step. */
  const backToList = (replace = false) => {
    const id = draftId();
    if (id !== null) presetDrafts.forget(id);
    setStarted(undefined);
    showParam(PRESET_PARAM, null, replace);
    setError(null);
    queueMicrotask(() => { heading?.focus(); });
  };

  /**
   * Runs one write; its answer replaces the list of the workspace it was sent for. True when it went
   * through and the page is still on that workspace: a late answer neither closes the editor, nor
   * says its error, nor ends the busy state of the workspace shown since.
   */
  const write = async (call: (workspace: string) => Promise<PreparedListResult>): Promise<boolean> => {
    if (busy()) return false;
    const workspace = ws().slug;
    const mine = shownFor;
    const here = () => mine === shownFor;
    setBusy(true);
    setError(null);
    try {
      takeList(workspace, await call(workspace));
      return here();
    } catch (err) {
      if (here()) setError(messageOf(err));
      return false;
    } finally {
      if (here()) setBusy(false);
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
  // An editor brought back from the address whose preset is gone closes silently.
  let editorShown: string | null = null;
  createEffect(() => {
    const e = editing();
    if (e === null || e.id === null || list() === undefined) return;
    if (edited() !== null) { editorShown = e.id; return; }
    const said = editorShown === e.id;
    backToList(true);
    if (said) setNotice(pst("edit.gone"));
  });
  // The drafts of presets gone from this workspace's list go too (another window deleted one).
  createEffect(() => {
    const l = list();
    if (l === undefined || l.error != null) return;
    const slug = ws().slug;
    const ids = new Set(l.presets.map((p) => draftIdOf(slug, p.id)));
    untrack(() => { presetDrafts.prune((id) => !id.startsWith(`${slug}/`) || id === draftIdOf(slug, null) || ids.has(id)); });
  });
  const edit = (next: Editing, start?: PresetForm) => {
    setError(null); setNotice(null);
    setStarted(start);
    if (start !== undefined) presetDrafts.set(draftIdOf(ws().slug, null), start);
    showParam(PRESET_PARAM, next.id ?? NEW_PRESET);
  };
  // The Start dialog's "Edit this prepared conversation": taken once the list is here, for this
  // workspace only. The same preset already open stays open; another editor open asks before its
  // changes go, as leaving it does.
  createEffect(() => {
    if (presetEditRequest() === null || list() === undefined) return;
    untrack(() => {
      const id = takePresetEdit(ws().slug);
      if (id === null || !presets().some((p) => p.id === id)) return;
      const open = editing();
      if (open?.id === id) return;
      if (open !== null && leaveEditor !== null) leaveEditor(() => { edit({ id }); });
      else edit({ id });
    });
  });
  const save = async (form: PresetForm) => {
    if (await set([editOf(edited(), form)])) backToList();
  };

  const shown = createMemo(() => presets().filter((p) => matchesFilter(p, filter())));
  const groups = createMemo(() => groupPresets(shown()));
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
  const editorPlaces = () => {
    const p = edited();
    return placesOf(plugins().data, presets(), p?.plugin === OWN ? p.places : []);
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="prepared-conversations">
      <Show
        when={editing()}
        // Keyed: another preset to edit is another editor, its form taken afresh.
        keyed
        fallback={
          <>
            <div class={PAGE_HEAD}>
              <div class={PAGE_TITLE}>
                <h1 ref={heading} tabindex="-1">{pageLabel("workspace/prepared-conversations")}</h1>
                <ScopeBadge scope="workspace" workspace={ws().name} />
                <WorkspaceScope workspace={ws()} />
                <span class={PC_SPACER} />
                <Button tone="primary" icon="plus" disabled={list() === undefined} data-action="preset-add" onPress={() => { edit({ id: null }); }}>
                  {pst("add")}
                </Button>
              </div>
              <p><b>{pst("intro.scope", { workspace: ws().name })}</b></p>
              <p>{pst("intro.what")}</p>
            </div>

            <Show when={presets().length > 0}>
              <PresetFilters presets={presets()} filter={filter()} label={label} onFilter={setFilter} />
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
                  <PresetsEmpty workspace={ws().name} onAdd={() => { edit({ id: null }); }} onExample={() => { edit({ id: null }, exampleForm()); }} />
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
                              placeName={label}
                              options={options()}
                              busy={busy()}
                              onShow={(shown) => { void set([hiddenEdit(preset, !shown)]); }}
                              onEdit={() => { edit({ id: preset.id }); }}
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
                          <GoneRow gone={gone} busy={busy()} onForget={() => { ask("forget", gone, gone.change.title ?? gone.id, gone.id.split(".")[0] ?? gone.id); }} />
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
              onChange={(place, shown) => { void set([wandEdit(place, shown)]); }}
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
          <Show when={e.id === null || edited() !== null} fallback={<output class={LOADING_LINE}>{pst("loading")}</output>}>
            <PreparedEditor
              preset={edited()}
              initial={e.id === null ? started() : undefined}
              draft={presetDrafts.get(draftIdOf(ws().slug, e.id)) ?? undefined}
              onDraft={(form) => { const id = draftId(); if (id === null) return; if (form === null) presetDrafts.forget(id); else presetDrafts.set(id, form); }}
              workspace={ws()}
              places={editorPlaces()}
              pluginName={(() => { const p = edited(); return p === null || p.plugin === OWN ? null : pluginName(p.plugin); })()}
              options={options()}
              optionsError={optionsError()}
              busy={busy()}
              error={error()}
              check={(params) => connection.request("prepared.check", params)}
              onSave={(form) => { void save(form); }}
              onReset={() => { const p = edited(); if (p !== null) void reset(p.id).then((ok) => { if (ok) backToList(); }); }}
              onCancel={() => { backToList(); }}
              registerLeave={(leave) => { leaveEditor = leave; }}
            />
          </Show>
        )}
      </Show>
    </div>
  );
}
