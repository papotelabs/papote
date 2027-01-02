// Settings › Papote › Keyboard shortcuts (`/settings/papote/keyboard-shortcuts?ws=<ws>`; wiki: Plugin manifest,
// "Keys and focus scopes", decision 29; mockup files/keyboard-shortcuts.html): every command of
// Papote and of the workspace's plugins with its keys, grouped by owner, searchable, conflicts
// shown, rebind by pressing the key cell, Reset per command, per owner and for all. The bindings
// are the person's, the same in every workspace; `?ws` only picks whose plugins are listed.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createMemo, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { keyLabel, onMac } from "../../plugins/keys";
import { shortcutList, type ShortcutFilter } from "../../keys/shortcutRows";
import { connection, messageOf } from "../../state/client";
import { keptRead, keptSignal } from "../../state/kept";
import { keyPlace, keys, loadKeys, overrides, resetBindings } from "../../state/keymap";
import { Button, Chip, ClearSearchButton, Glyph, LucideIcon, TextField } from "../lib";
import { PAGE_TITLE } from "./look";
import { ScopeBadge } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { ShortcutRow } from "./ShortcutRow";
import { WorkspaceScope } from "./WorkspaceScope";

const T = {
  lead: "Every command's keys, from Papote and from each plugin of the workspace.",
  saved: "Your own keymap: saved in Papote's store on this computer, the same in every workspace, not in the workspace's files. Only what differs from the defaults is kept.",
  search: "Search the shortcuts",
  searchHint: "Search by command, id or keys, e.g. “ctrl shift f” or files.find",
  filters: "Show",
  all: (n: number) => `All · ${n}`,
  yours: (n: number) => `Set by you · ${n}`,
  conflicts: (n: number) => `Conflicts · ${n}`,
  resetAll: "Reset all…",
  resetAllAsk: (n: number) => `Reset all ${n} keys you set to the defaults of Papote and the plugins?`,
  cancel: "Cancel",
  resetAllDo: "Reset all",
  conflictNote: (n: number) => `${n} commands share a key with another command of their scope. Until you settle it, the one listed first has it.`,
  legendLocked: "reserved by Papote: cannot be changed",
  legendYours: "set by you",
  legendClash: "same key, same scope",
  command: "Command",
  keysCol: "Keys",
  keysHint: "· press to change",
  scope: "Scope",
  resetCol: "Reset",
  nothingChanged: "nothing changed",
  resetOwner: (name: string, n: number) => `Reset the keys of ${name} · ${n}`,
  gone: (ws: string) => `Not in ${ws}`,
  goneNote: "kept: it comes back with the plugin",
  forget: "Forget",
  empty: "No command matches.",
  loading: "Loading your key bindings…",
  failed: (m: string) => `Your key bindings could not be read: ${m}`,
  retry: "Retry",
  offline: "Not connected: the keys shown are the defaults; changes wait for the connection.",
  foot: (mac: boolean) =>
    `Keys are shown for this computer: Mod is ${mac ? "⌘" : "Ctrl"} here. Browsers keep Ctrl W, Ctrl T and Ctrl N for themselves; they work in the desktop app. No chords: Ctrl K is the palette.`,
} as const;

/** The search and the filter, kept on this machine as the bindings are the same everywhere. */
const shortcutQuery = keptSignal("settings.shortcuts.query", "", keptRead.text(200), { draft: true });
const shortcutFilter = keptSignal<ShortcutFilter>("settings.shortcuts.filter", "all", keptRead.oneOf(["all", "yours", "conflicts"]));

export function KeyboardShortcuts(props: { snapshot: WorkspaceSnapshot }) {
  const mac = onMac();
  const label = (k: string) => keyLabel(k, mac);
  const [query, setQuery] = shortcutQuery;
  let searchInput: HTMLInputElement | undefined;
  const [filter, setFilter] = shortcutFilter;
  const [recording, setRecording] = createSignal<string | null>(null);
  const [askAll, setAskAll] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  // Another window may have changed them: there is no topic.
  onMount(loadKeys);

  const defs = createMemo(() => keyPlace().commands.map((c) => c.def));
  const list = createMemo(() => shortcutList(defs(), keys.bindings, overrides(), query(), filter(), mac, label));
  const wsName = () => props.snapshot.workspace.name;

  const reset = async (params: Parameters<typeof resetBindings>[0]) => {
    setError(null);
    try {
      await resetBindings(params);
      setAskAll(false);
    } catch (e) {
      setError(messageOf(e));
    }
  };
  const resetAll = () => reset({ owners: [...new Set(keys.bindings.map((b) => b.owner))] });

  return (
    <div class="stack settings-main ks-page" data-settings-page="keyboard-shortcuts">
      <div class="page-head">
        <div class={PAGE_TITLE}>
          <h1>{pageLabel("papote/keyboard-shortcuts")}</h1>
          <ScopeBadge scope="all" />
        </div>
        <p>{T.lead}</p>
        <p class="xs muted" data-part="workspace"><WorkspaceScope workspace={props.snapshot.workspace} kind="plugins" /></p>
      </div>

      <div class="savedin" data-part="saved-in">
        <i class="ico ico-lock" aria-hidden="true" />
        <span>{T.saved}</span>
      </div>

      <Switch>
        <Match when={keys.status === "error"}>
          <div class="notice bad" role="alert" data-view-error="keys">
            {T.failed(keys.error ?? "")} <Button onPress={loadKeys}>{T.retry}</Button>
            <InvestigateError surface="settings" area="Keyboard shortcuts" message={T.failed(keys.error ?? "")} />
          </div>
        </Match>
        <Match when={connection.status().kind !== "ready"}>
          <output class="block notice">{T.offline}</output>
        </Match>
        <Match when={keys.status === "loading"}>
          <output class="block loading-line">{T.loading}</output>
        </Match>
      </Switch>

      <Show when={list().counts.conflicts > 0}>
        <output class="block inert" data-part="conflicts">
          {T.conflictNote(list().counts.conflicts)}
          <span class="spacer" />
          <Button emphasis="low" onPress={() => { setFilter("conflicts"); }}>{T.conflicts(list().counts.conflicts)}</Button>
        </output>
      </Show>

      <div class="ks-tools">
        <div class="ks-search">
          <LucideIcon name="search" />
          <TextField ref={(el) => { searchInput = el; }} type="search" aria-label={T.search} placeholder={T.searchHint} value={query()} onInput={(v) => { setQuery(v); }} data-part="ks-search" />
          <Show when={query() !== ""}><ClearSearchButton onClear={() => { setQuery(""); searchInput?.focus(); }} /></Show>
        </div>
        <fieldset class="m-0 min-inline-0 border-0 p-0 row wrap" aria-label={T.filters}>
          <Chip selected={filter() === "all"} onPress={() => { setFilter("all"); }} data-filter="all">{T.all(list().counts.all)}</Chip>
          <Chip selected={filter() === "yours"} onPress={() => { setFilter("yours"); }} data-filter="yours">{T.yours(list().counts.yours)}</Chip>
          <Chip selected={filter() === "conflicts"} onPress={() => { setFilter("conflicts"); }} data-filter="conflicts">{T.conflicts(list().counts.conflicts)}</Chip>
        </fieldset>
        <Button data-action="reset-all" disabled={keys.bindings.length === 0} onPress={() => setAskAll(true)}>{T.resetAll}</Button>
      </div>
      <Show when={askAll()}>
        <div class="resolve" role="alert" data-ask="reset-all">
          <span>{T.resetAllAsk(keys.bindings.length)}</span>
          <span class="spacer" />
          <Button onPress={() => setAskAll(false)}>{T.cancel}</Button>
          <Button tone="primary" data-action="reset-all-confirm" onPress={() => { void resetAll(); }}>{T.resetAllDo}</Button>
        </div>
      </Show>
      <Show when={error()}>{(m) => <><p class="form-error" role="alert">{m()}</p><InvestigateError surface="settings" area="Keyboard shortcuts" message={m()} /></>}</Show>

      <div class="ks-legend" aria-hidden="true">
        <span><i class="ico ico-lock" /> {T.legendLocked}</span>
        <span><span class="keycell set-by-you">…</span> {T.legendYours}</span>
        <span><span class="clash"><Glyph name="triangle-alert" /></span> {T.legendClash}</span>
      </div>

      <section class="panel ks-panel" aria-label={pageLabel("papote/keyboard-shortcuts")}>
        <table class="ks">
          <thead>
            <tr>
              <th scope="col" class="ks-col-cmd">{T.command}</th>
              <th scope="col">{T.keysCol} <span class="ks-hint">{T.keysHint}</span></th>
              <th scope="col" class="ks-col-scope">{T.scope}</th>
              <th scope="col" class="ks-col-reset"><span class="sr-only">{T.resetCol}</span></th>
            </tr>
          </thead>
          <For each={list().groups}>
            {(g) => (
              <tbody data-owner={g.owner}>
                <tr class="owner">
                  {/* The owner's Reset spans Scope and Reset: its words never widen the fixed columns. */}
                  <th colspan="2" scope="rowgroup">{g.name}</th>
                  <td colspan="2" class="ks-owner-reset">
                    <Show when={g.yours > 0} fallback={<span class="ks-quiet">{T.nothingChanged}</span>}>
                      <Button emphasis="low" data-action="reset-owner" onPress={() => { void reset({ owners: [g.owner] }); }}>
                        {T.resetOwner(g.name, g.yours)}
                      </Button>
                    </Show>
                  </td>
                </tr>
                <For each={g.rows}>
                  {(row) => (
                    <ShortcutRow
                      row={row}
                      defs={defs()}
                      recording={recording() === row.key}
                      onRecord={(on) => setRecording(on ? row.key : null)}
                    />
                  )}
                </For>
              </tbody>
            )}
          </For>
          <Show when={list().gone.length > 0}>
            <tbody data-owner="gone">
              <tr class="owner"><th colspan="4" scope="rowgroup">{T.gone(wsName())}</th></tr>
              <For each={list().gone}>
                {(b) => (
                  <tr class="gone" data-command={`${b.owner}.${b.command}`}>
                    <th scope="row">{b.command}<span class="cid">{b.owner}.{b.command}</span></th>
                    <td>
                      <span class="keycell set-by-you">
                        <For each={b.keys} fallback={<span class="none">—</span>}>{(k) => <kbd class="kbd">{label(k)}</kbd>}</For>
                      </span>{" "}
                      <span class="overridden">{T.goneNote}</span>
                    </td>
                    <td class="scope" />
                    <td>
                      <Button emphasis="low" data-action="forget" onPress={() => { void reset({ commands: [{ owner: b.owner, command: b.command }] }); }}>
                        {T.forget}
                      </Button>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </Show>
        </table>
        <Show when={list().groups.length === 0 && list().gone.length === 0}>
          <output class="block pal-note">{T.empty}</output>
        </Show>
      </section>

      <p class="xs muted">{T.foot(mac)}</p>
    </div>
  );
}
