// The Ctrl K palette (mockups: generic/app-shell-workspace.html #palette, files/search.html
// #cmdk-pal): a search field over the commands (the shell's and the plugins' `shell.command`),
// the workspaces and the conversations whose name holds what is typed (state/paletteNames.ts, on
// Home as in a workspace),
// then each `shell.search` provider's groups (Files: "Files", then decision 18's "Search" rows).
// A combobox with its listbox: the arrows choose, Enter runs, Esc closes; a result's `shortcut`
// runs it from anywhere in the palette. The highlighted row stays on its item while the list
// updates under it, until the query changes. "Nothing matches" waits for the providers and for the
// conversations' and workspaces' lists. A modal <dialog>: the page behind is inert meanwhile.

import { For, Show, createEffect, createMemo, createSignal, on, type JSX } from "solid-js";
import { pressBinding, sameKeys } from "../../keys/chord";
import { matchCommands, type CommandMatch } from "../../keys/commandMatch";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { PAPOTE, keysOf } from "../../keys/keymap";
import { SEARCH_DEFAULTS } from "../../keys/paletteSearch";
import { groupAnswers, type SearchResult } from "../../keys/searchResults";
import { keyLabel, onMac } from "../../plugins/keys";
import { connection, useTopic, workspaces } from "../../state/client";
import { keyPlace, overrides, type RunnableCommand } from "../../state/keymap";
import { closePalette, paletteAnswers, paletteContext, paletteOpen, palettePending, paletteQuery, runResult, setPaletteQuery } from "../../state/palette";
import { nameHref, nameRows, type NameRow } from "../../state/paletteNames";
import { ps } from "../../state/paletteStrings";
import { currentAddress, framedWorkspace, navigate } from "../../state/router";
import { IconButton } from "../lib/Button";
import { LucideIcon } from "../lib/Icon";
import { pressCounts } from "../lib/trustedPress";

/** English for now, in one place (wiki: UI component guidelines, "Until the layer exists"). */
const T = {
  label: "Search or run a command",
  results: "Commands and results",
  commands: "Commands",
  close: "Close",
  nothing: (q: string) => `Nothing matches “${q}”.`,
  searching: "Searching…",
  offline: "Not connected: plugins' results and commands wait for the connection.",
  noWorkspace: "Open a workspace to search its plugins too.",
  foot: "↑↓ choose · ↵ run or open · Esc close",
  from: (name: string) => `from ${name}`,
  more: (n: number) => `${n} more not shown`,
} as const;

type Row =
  | { key: string; kind: "command"; match: CommandMatch<RunnableCommand> }
  | { key: string; kind: "name"; name: NameRow }
  | { key: string; kind: "result"; result: SearchResult };

/** The groups of names, in the order drawn. */
const NAME_GROUPS = ["workspaces", "conversations"] as const;

/** A DOM id for a row: its key may hold any character. */
const rowId = (index: number) => `palette-row-${index}`;

export function Palette() {
  const mac = onMac();
  let dialog: HTMLDialogElement | undefined;
  let input: HTMLInputElement | undefined;
  let returnTo: Element | null = null;
  const [chosen, setChosen] = createSignal<string | null>(null);

  const commands = createMemo(() => matchCommands(keyPlace().commands, paletteQuery()));
  const groups = createMemo(() => groupAnswers(paletteAnswers(), SEARCH_DEFAULTS.total));
  const commandRows = createMemo(() => commands().map((match): Row => ({ key: `c\n${match.item.def.owner}.${match.item.def.id}`, kind: "command", match })));
  // The command rows are drawn by key, a string <For> keeps from one keystroke to the next: each
  // row reads its match (the marked part of its title) again, rather than being drawn anew.
  const commandKeys = createMemo(() => commandRows().map((r) => r.key));
  const commandRowOf = createMemo(() => new Map(commandRows().map((r) => [r.key, r])));
  /** The row of `key` now; the last one known while the list drops it. */
  const commandRow = (key: string): (() => Row) => {
    let kept: Row | undefined;
    return () => {
      kept = commandRowOf().get(key) ?? kept;
      if (kept === undefined) throw new Error(`no palette row ${key}`);
      return kept;
    };
  };
  // The conversations' headers (Home's topic: every workspace's), held only while the palette is open.
  const headers = useTopic<ConversationsSnapshot>(() => (paletteOpen() ? "conversations" : null));
  const names = createMemo(() => nameRows(paletteQuery(), workspaces.list, headers().data?.conversations));
  /** The workspaces, then the conversations, found by name: each group that has a row. */
  const nameGroups = createMemo(() =>
    NAME_GROUPS.map((id) => ({
      id,
      rows: names()[id].map((name): Row => ({ key: `n\n${name.kind}\n${name.id}`, kind: "name", name })),
    })).filter((g) => g.rows.length > 0),
  );
  const rows = createMemo<Row[]>(() => [
    ...commandRows(),
    ...nameGroups().flatMap((g) => g.rows),
    ...groups().flatMap((g) => g.results.map((result): Row => ({ key: `r\n${result.key}`, kind: "result", result }))),
  ]);
  /** The default: the first row that is not `secondary` (decision 18: a Search row never is). */
  const fallback = () => rows().find((r) => r.kind !== "result" || !r.result.secondary)?.key ?? null;
  /** Each row's index by key, built once per list: each row asks for its own at every keystroke. */
  const rowIndex = createMemo(() => {
    const index = new Map<string, number>();
    rows().forEach((r, i) => { if (!index.has(r.key)) index.set(r.key, i); });
    return index;
  });
  const indexOf = (key: string | null) => (key === null ? -1 : rowIndex().get(key) ?? -1);
  /** The query (and opening) the held row was chosen for: a new one lets it go. */
  let heldFor = "";
  /**
   * The highlighted row, by key: the person's choice while it is listed; else the row highlighted
   * already, held while the list updates (a conversation's activity reorders it, results come in),
   * as long as it is listed and the query is the same; else the default. Enter runs this one.
   */
  const selected = createMemo<string | null>((held) => {
    const c = chosen();
    if (c !== null && rowIndex().has(c)) return c;
    const now = `${String(paletteOpen())}\n${paletteQuery()}`;
    const keep = now === heldFor && held !== null && rowIndex().has(held);
    heldFor = now;
    return keep ? held : fallback();
  }, null);
  /**
   * A query names conversations and workspaces too: while their lists load, nothing matching is
   * not known yet, so it is "Searching…" rather than "Nothing matches".
   */
  const namesLoading = () => paletteQuery().trim() !== "" && (headers().status === "loading" || workspaces.status === "loading");
  const searching = () => palettePending() > 0 || namesLoading();
  const more = () => paletteAnswers().reduce((n, a) => n + a.more, 0);
  const pluginName = (id: string) => keyPlace().providers.find((p) => p.plugin.id === id)?.plugin.name ?? id;

  createEffect(on(paletteOpen, (isOpen) => {
    if (!dialog) return;
    if (isOpen && !dialog.open) {
      returnTo = document.activeElement;
      setChosen(null);
      dialog.showModal();
      input?.focus();
    } else if (!isOpen && dialog.open) {
      dialog.close();
      if (returnTo instanceof HTMLElement && returnTo.isConnected) returnTo.focus();
      returnTo = null;
    }
  }));
  // The chosen row stays in view.
  createEffect(on(selected, (key) => {
    const i = indexOf(key);
    if (i >= 0) document.getElementById(rowId(i))?.scrollIntoView({ block: "nearest" });
  }));

  const run = (row: Row) => {
    if (row.kind === "result") {
      void runResult(row.result);
      return;
    }
    if (row.kind === "name") {
      // Where the switcher's row, or the agents menu's, leads.
      const to = nameHref(row.name, currentAddress(), framedWorkspace());
      closePalette();
      navigate(to);
      return;
    }
    const context = paletteContext();
    closePalette();
    void row.match.item.run(context, "palette");
  };
  const move = (by: number) => {
    const list = rows();
    if (list.length === 0) return;
    const at = indexOf(selected());
    setChosen(list[nextIndex(at, by, list.length)]?.key ?? null);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      move(e.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (e.key === "Enter" && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
      e.preventDefault();
      const row = rows()[indexOf(selected())];
      if (row && pressCounts(e, input)) run(row);
      return;
    }
    // A result's own key (`Alt+Enter`: find in the open file) runs it wherever the selection is.
    const press = pressBinding(e, mac);
    if (press === null) return;
    const hit = rows().find((r) => r.kind === "result" && r.result.shortcut !== null && sameKeys(r.result.shortcut, press, mac));
    if (hit) {
      e.preventDefault();
      if (pressCounts(e, input)) run(hit);
    }
  };

  const rowView = (row: () => Row, index: () => number): JSX.Element => {
    const isSel = () => selected() === row().key;
    const secondary = () => { const r = row(); return r.kind === "result" && r.result.secondary; };
    const dataRow = () => {
      const r = row();
      if (r.kind === "command") return `${r.match.item.def.owner}.${r.match.item.def.id}`;
      return r.kind === "name" ? `${r.name.kind}:${r.name.id}` : r.result.key.replace(/\n/g, ":");
    };
    const match = () => { const r = row(); return r.kind === "command" ? r.match : null; };
    const name = () => { const r = row(); return r.kind === "name" ? r.name : null; };
    const result = () => { const r = row(); return r.kind === "result" ? r.result : null; };
    // The row itself: a press runs it only when it is the person's, on it (ui/lib/trustedPress.ts).
    let rowEl: HTMLDivElement | undefined;
    return (
      <div
        ref={rowEl}
        id={rowId(index())}
        role="option"
        tabIndex={-1}
        class="pal-row"
        classList={{ sel: isSel(), secondary: secondary() }}
        aria-selected={isSel()}
        data-row={dataRow()}
        // The field keeps focus: a press chooses, it does not blur.
        onPointerDown={(e) => { e.preventDefault(); }}
        onPointerMove={() => { if (!isSel()) setChosen(row().key); }}
        onClick={(e) => { if (rowEl !== undefined && pressCounts(e, rowEl)) run(row()); }}
      >
        <Show when={match()} fallback={<Show when={name()} fallback={<ResultLine result={result()} />}>{(n) => <NameLine name={n()} />}</Show>}>
          {(m) => <CommandLine match={m()} />}
        </Show>
        <Show when={isSel()}><kbd class="pal-enter" aria-hidden="true">↵</kbd></Show>
      </div>
    );
  };

  const CommandLine = (p: { match: CommandMatch<RunnableCommand> }) => {
    const def = () => p.match.item.def;
    const first = () => keysOf(def(), overrides())[0];
    return (
      <>
        <span class="pal-ico"><LucideIcon name={def().icon ?? null} /></span>
        <span class="t">
          <Marked text={def().title} mark={p.match.mark} />
          {/* A plugin's command says whose it is; the shell's own needs no "Papote" after it. */}
          <Show when={def().owner !== PAPOTE}><span class="pal-from"> · {def().ownerName}</span></Show>
        </span>
        <Show when={first()}>{(k) => <kbd class="kbd">{keyLabel(k(), mac)}</kbd>}</Show>
      </>
    );
  };

  /** A workspace or a conversation found by name: its title, then a conversation's workspace in quiet text. */
  const NameLine = (p: { name: NameRow }) => (
    <>
      <span class="pal-ico"><LucideIcon name={p.name.kind === "workspace" ? "layout-dashboard" : "message-square"} /></span>
      <span class="t">
        <Marked text={p.name.title} mark={p.name.mark} />
        <Show when={p.name.detail}>{(d) => <span class="pal-from"> · {d()}</span>}</Show>
      </span>
    </>
  );

  const ResultLine = (p: { result: SearchResult | null }) => (
    <Show when={p.result}>
      {(r) => (
        <>
          <span class="pal-ico"><LucideIcon name={r().icon} /></span>
          <span class="t">
            <Marked text={r().title} mark={markOf(r().title, paletteQuery())} />
            <Show when={r().detail}>{(d) => <span class="pal-from"> · {d()}</span>}</Show>
          </span>
          <Show when={r().shortcut}>{(k) => <kbd class="kbd">{keyLabel(k(), mac)}</kbd>}</Show>
        </>
      )}
    </Show>
  );

  return (
    <dialog
      ref={dialog}
      class="pal-dialog"
      data-palette
      data-key-scope="palette"
      aria-label={T.label}
      onCancel={(e) => {
        e.preventDefault();
        closePalette();
      }}
      onClick={(e) => { if (e.target === e.currentTarget) closePalette(); }}
    >
      <div class="palette" id="palette">
        <div class="palette-in">
          <LucideIcon name="search" />
          <input
            ref={input}
            type="text"
            role="combobox"
            aria-label={T.label}
            aria-expanded={paletteOpen()}
            aria-controls="palette-list"
            aria-autocomplete="list"
            aria-activedescendant={indexOf(selected()) >= 0 ? rowId(indexOf(selected())) : undefined}
            autocomplete="off"
            spellcheck={false}
            placeholder={T.label}
            value={paletteQuery()}
            onInput={(e) => {
              setChosen(null);
              setPaletteQuery(e.currentTarget.value);
            }}
            onKeyDown={onKey}
          />
          <IconButton icon="x" label={T.close} data-action="close-palette" onPress={() => { closePalette(); }} />
        </div>
        <div class="palette-list" id="palette-list" role="listbox" aria-label={T.results}>
          <Show when={commands().length > 0}>
            <div role="group" aria-labelledby="pal-g-commands">
              <div class="pal-group" id="pal-g-commands">{T.commands}</div>
              <For each={commandKeys()}>{(key) => rowView(commandRow(key), () => indexOf(key))}</For>
            </div>
          </Show>
          <For each={nameGroups()}>
            {(g) => (
              <div role="group" aria-labelledby={`pal-g-${g.id}`} data-group={g.id}>
                <div class="pal-group" id={`pal-g-${g.id}`}>{ps(`group.${g.id}`)}</div>
                <For each={g.rows}>{(row) => rowView(() => row, () => indexOf(row.key))}</For>
              </div>
            )}
          </For>
          <For each={groups()}>
            {(g, gi) => (
              <div role="group" aria-labelledby={`pal-g-${gi()}`} data-group={g.title}>
                <div class="pal-group" id={`pal-g-${gi()}`}>
                  {g.title} <span class="pal-from">{T.from(pluginName(g.plugin))}</span>
                </div>
                <For each={g.results}>{(result) => {
                  const row: Row = { key: `r\n${result.key}`, kind: "result", result };
                  return rowView(() => row, () => indexOf(row.key));
                }}</For>
              </div>
            )}
          </For>
          <Show when={rows().length === 0 && !searching()}>
            <output class="pal-note block">{T.nothing(paletteQuery().trim())}</output>
          </Show>
        </div>
        <div class="palette-foot">
          <span>{T.foot}</span>
          <Show when={searching()}><output>{T.searching}</output></Show>
          <Show when={more() > 0}><span>{T.more(more())}</span></Show>
          <Show when={connection.status().kind !== "ready"}><output>{T.offline}</output></Show>
          <Show when={keyPlace().workspace === null && paletteQuery().trim() !== ""}><span>{T.noWorkspace}</span></Show>
        </div>
      </div>
    </dialog>
  );
}

/** The row an arrow lands on from `at` (-1: none selected yet), wrapping at both ends. */
function nextIndex(at: number, by: number, count: number): number {
  if (at >= 0) return (at + by + count) % count;
  return by > 0 ? 0 : count - 1;
}

/** Where `query` stands in `title`, case ignored; null when it does not. */
function markOf(title: string, query: string): { start: number; end: number } | null {
  const q = query.trim().toLocaleLowerCase();
  if (q === "") return null;
  const at = title.toLocaleLowerCase().indexOf(q);
  return at >= 0 && title.length === title.toLocaleLowerCase().length ? { start: at, end: at + q.length } : null;
}

function Marked(props: { text: string; mark: { start: number; end: number } | null }) {
  return (
    <Show when={props.mark} fallback={props.text}>
      {(m) => (
        <>
          {props.text.slice(0, m().start)}
          <mark>{props.text.slice(m().start, m().end)}</mark>
          {props.text.slice(m().end)}
        </>
      )}
    </Show>
  );
}
