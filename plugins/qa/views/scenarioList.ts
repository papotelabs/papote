// The left side of the QA tab: its header (QA; New scenario, Run all, Fix all), the filter (text and
// tag chips), the scenarios as a virtual `ui-tree` of folders (name, the last result's badge, a Run
// button) and the files the backend could not read. The tab owns the data and
// the selection: this draws them, and sends only what changed.

import {
  el, insert, remove, send, setProp, setText, text, virtualRows,
  type ElementNode, type SelectPayload, type VirtualRows, type WireText,
} from "@papote/plugin/view";
import type { ScenarioRow } from "../shared/types.ts";
import { resultOf } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { resultBadge } from "./parts.ts";
import type { Strings } from "./strings.ts";
import { tagChips } from "./tagChips.ts";
import { anchorAfter, dirOfKey, rangeKeys, treeRows, type TreeRow } from "./tree.ts";

/** The key that selects every scenario, as the Runner's list names it. */
const SELECT_ALL = "Mod+A";

/** What the list asks of the tab. */
export interface ListHooks {
  /** A row was activated (a double-click, Enter): a scenario's `key` (its id) is shown alone, a folder's opens or closes. */
  select(key: string): void;
  /** The person's selection changed (a click, Ctrl/Cmd or Shift+click, a key): every key selected (scenario ids and folder keys), a Shift range whole and in the list's order; `plain`: a click with no modifier. */
  pick(keys: string[], plain: boolean): void;
  /** Folder `path` was opened or closed by its arrow. */
  toggleDir(path: string, open: boolean): void;
  /** Run on a folder's row: every scenario under it. */
  runDir(path: string): void;
  /** Ctrl/Cmd+A on the list. */
  selectAll(): void;
  /** A right-click or the Menu key on the row `key` (a scenario's id or a folder's key; none: below the rows), at `at`. */
  menu(key: string | undefined, at: { x: number; y: number }): void;
  run(scenario: ScenarioRow): void;
  newScenario(): void;
  runAll(): void;
  fixAll(): void;
  showFindings(): void;
  setText(text: string): void;
  toggleTag(tag: string): void;
  /** The "+N more" or "Show less" chip was pressed. */
  toggleTagsOpen(): void;
}

/** What the list shows. */
export interface ListState {
  /** The scenarios the filter lets through. */
  rows: readonly ScenarioRow[];
  /** Every folder that exists, and the ones the person closed. */
  dirs: readonly string[];
  collapsed: ReadonlySet<string>;
  /** How many scenarios there are, filtered or not. */
  total: number;
  /** The selected scenarios' ids. */
  selected: readonly string[];
  tags: readonly string[];
  chosenTags: ReadonlySet<string>;
  /** The chips show every tag, not one line of them. */
  tagsOpen: boolean;
  filterText: string;
  problems: readonly { file: string; problem: string }[];
  /** The header's counts. */
  runCount: number;
  fixCount: number;
  findingCount: number;
  /** The centre shows the findings of every run. */
  findingsOpen: boolean;
}

/** The notice about scenario files that could not be read, with a `file:` link to each. */
function problemsNotice(s: Strings, problems: ListState["problems"]): ElementNode | null {
  if (problems.length === 0) return null;
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", { size: "small", emphasis: "low" }, [s.plural("problems", problems.length)]),
    ...problems.map((p) => el("ui-row", { gap: 2, wrap: true }, [
      el("ui-link", { href: `file:${p.file}` }, [p.file]),
      el("ui-text", { size: "small", emphasis: "low" }, [p.problem]),
    ])),
  ]);
}

export class ScenarioList {
  /** The whole left side. */
  readonly node: ElementNode;
  private readonly s: Strings;
  private readonly hooks: ListHooks;
  private readonly list: ElementNode<"ui-tree">;
  private readonly virtual: VirtualRows;
  private readonly runText: WireText;
  private readonly fixText: WireText;
  private readonly findingsText: WireText;
  private readonly runAll: ElementNode<"ui-button">;
  private readonly fixAll: ElementNode<"ui-button">;
  private readonly findingsButton: ElementNode<"ui-button">;
  private readonly chips: Place;
  private readonly notes: Place;
  private rows: readonly TreeRow[] = [];
  private sig = "";
  /** The selection the shell shows, as far as this view knows. */
  private shown: readonly string[] = [];
  /** The selection as the tab last drew it: what Ctrl+Shift keeps (the shell's own range may be wrong). */
  private known: readonly string[] = [];
  /** The key of the row the last selection without Shift was on: where a Shift range starts, whatever the rows became since. */
  private anchor: string | null = null;

  constructor(hooks: ListHooks, s: Strings, filterText: string) {
    this.hooks = hooks;
    this.s = s;
    this.virtual = virtualRows({ insert, remove }, () => this.rows.length, (i) => {
      const row = this.rows[i];
      return row ? this.row(row, i) : null;
    }, { margin: 10 });
    // A `ui-tree`, not a `ui-list`: only a tree draws a folder's open/close arrow and opens and
    // closes it with the Right and Left keys.
    this.list = el("ui-tree", { count: 0, label: s.t("scenarioList"), density: "regular", typeahead: true, multiselect: true, keys: [SELECT_ALL], keep: "scenarios" }, [], {
      range: ({ from, to }) => send(...this.virtual.range(from, to)),
      select: (p: Pick<SelectPayload, "selected" | "via"> & Partial<Pick<SelectPayload, "mods" | "key" | "index" | "anchor">>) => {
        const keys = rangeKeys(p, this.rows, { anchor: this.anchor, selected: this.known });
        this.anchor = anchorAfter(p, this.rows, this.anchor);
        // What the shell shows; a Shift range it built otherwise differs, so `update` sends the whole one back.
        this.shown = p.selected;
        hooks.pick(keys, p.via === "click" && !p.mods?.ctrl && !p.mods?.shift);
      },
      activate: ({ key }) => hooks.select(key),
      toggle: ({ key, expanded }) => hooks.toggleDir(dirOfKey(key), expanded),
      contextmenu: ({ key, x, y }) => hooks.menu(key, { x, y }),
      key: ({ name }) => {
        if (name === SELECT_ALL) hooks.selectAll();
      },
    });
    this.virtual.attach(this.list);
    this.runText = text(s.t("runAll", { count: 0 }));
    this.fixText = text(s.t("fixAll", { count: 0 }));
    this.findingsText = text(s.t("allFindings", { count: 0 }));
    this.runAll = el("ui-button", { icon: "play", disabled: true }, [this.runText], { press: () => hooks.runAll() });
    this.fixAll = el("ui-button", { icon: "wrench", disabled: true }, [this.fixText], { press: () => hooks.fixAll() });
    this.findingsButton = el("ui-button", { icon: "bug", emphasis: "low" }, [this.findingsText], { press: () => hooks.showFindings() });
    this.chips = new Place(el("ui-stack", { gap: 0 }, []));
    this.notes = new Place(el("ui-stack", { gap: 1 }, []));
    const head = el("ui-page-header", { title: s.t("title"), icon: "bug" }, [
      el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions") }, [
        el("ui-button", { icon: "plus" }, [s.t("newScenario")], { press: () => hooks.newScenario() }),
        this.runAll,
        this.fixAll,
      ]),
    ]);
    const filter = el("ui-text-field", { label: s.t("filter"), labelHidden: true, search: true, placeholder: s.t("filterPlaceholder"), value: filterText }, [], {
      input: ({ value }) => hooks.setText(value),
    });
    this.node = el("ui-stack", { gap: 0 }, [
      head,
      el("ui-stack", { gap: 2, pad: 3 }, [filter, this.chips.node, this.findingsButton, this.notes.node, this.list]),
    ]);
  }

  private row(row: TreeRow, index: number): ElementNode<"ui-list-item"> {
    const s = this.s;
    if (row.kind === "dir") {
      return el("ui-list-item", { index, key: row.key, depth: row.depth, label: row.name, icon: row.expanded ? "folder-open" : "folder", expandable: true, expanded: row.expanded }, [
        el("ui-text", { emphasis: "low", size: "small" }, [String(row.count)]),
        el("ui-icon-button", { icon: "play", size: "small", label: s.t("runFolder", { name: row.name }), disabled: row.count === 0 }, [], { press: () => this.hooks.runDir(row.path) }),
      ]);
    }
    const scenario = row.scenario;
    return el("ui-list-item", { index, key: scenario.id, depth: row.depth, label: scenario.name }, [
      resultBadge(s, resultOf(scenario.last)),
      el("ui-icon-button", { icon: "play", size: "small", label: s.t("runRow", { name: scenario.name }) }, [], { press: () => this.hooks.run(scenario) }),
    ]);
  }

  /** Sends what changed since the last call. */
  update(state: ListState): void {
    const s = this.s;
    this.rows = treeRows(state.rows, state.dirs, state.collapsed, state.filterText.trim() !== "" || state.chosenTags.size > 0);
    const records = [];
    const sig = JSON.stringify(this.rows);
    if (sig !== this.sig) {
      this.sig = sig;
      records.push(setProp(this.list, "count", this.rows.length), ...this.virtual.refresh());
    }
    if (state.selected.length !== this.shown.length || state.selected.some((id, i) => id !== this.shown[i])) {
      this.shown = state.selected;
      records.push(setProp(this.list, "selected", [...state.selected]));
    }
    this.known = state.selected;
    records.push(
      setText(this.runText, s.t("runAll", { count: state.runCount })),
      setProp(this.runAll, "disabled", state.runCount === 0),
      setText(this.fixText, s.t("fixAll", { count: state.fixCount })),
      setProp(this.fixAll, "disabled", state.fixCount === 0),
      setText(this.findingsText, s.t("allFindings", { count: state.findingCount })),
      setProp(this.findingsButton, "tone", state.findingsOpen ? "primary" : null),
    );
    send(...records);
    this.chips.set(JSON.stringify([state.tags, [...state.chosenTags], state.tagsOpen]), () => this.chipRow(state));
    const missing = state.total > 0 && state.rows.length === 0;
    this.notes.set(JSON.stringify([state.problems, missing]), () => this.noteStack(state.problems, missing));
  }

  private chipRow(state: ListState): ElementNode | null {
    if (state.tags.length === 0) return null;
    const { shown, hidden, toggle } = tagChips(state.tags, state.chosenTags, state.tagsOpen);
    const chips = shown.map((tag) => (
      el("ui-chip", { label: tag, selected: state.chosenTags.has(tag), size: "small" }, [], { press: () => this.hooks.toggleTag(tag) })
    ));
    if (toggle !== null) {
      const label = toggle === "more" ? this.s.t("tagsMore", { count: hidden }) : this.s.t("tagsLess");
      chips.push(el("ui-chip", { label, size: "small" }, [], { press: () => this.hooks.toggleTagsOpen() }));
    }
    return el("ui-row", { gap: 1, wrap: true }, chips);
  }

  private noteStack(problems: ListState["problems"], missing: boolean): ElementNode | null {
    const parts: ElementNode[] = [];
    if (missing) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [this.s.t("noScenarioMatch")]));
    const unread = problemsNotice(this.s, problems);
    if (unread) parts.push(unread);
    return parts.length === 0 ? null : el("ui-stack", { gap: 1 }, parts);
  }
}
