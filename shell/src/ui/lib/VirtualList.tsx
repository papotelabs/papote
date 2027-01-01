// A virtual list or tree (wiki: Remote rendering, "Virtual lists"): `count` rows, of which only
// those near the view are drawn, each placed by its index at a fixed height. The rows come from
// the caller (`row(index)`), which asks for them with `onRange`; a row it does not hold yet is a
// skeleton. Focus stays on the list (`aria-activedescendant`), and the list owns the keys among
// rows: ↑ ↓ Home End Page Up/Down move, Shift extends, Ctrl moves focus alone (multiselect), Space
// selects, Enter activates, → ← open, close and climb a tree, letters type ahead. The caller owns
// `selected` and `focusKey`; a change calls back and the caller sets them back. A flat list's rows
// may move (`onReorder`, listReorder.ts): a grip, a drag or Alt+↑/↓; the caller moves them.

import { For, Show, createContext, createEffect, createMemo, createSignal, on, onCleanup, onMount, untrack, type JSX } from "solid-js";
import type { Density, Mods, RowRef, ScrollTo, SelectVia, Tone } from "@papote/plugin";
import { Icon } from "./Icon";
import { FOCUS_INSET, TONE_TEXT } from "./look";
import { cx, inControl, inOwnMenu } from "./native";
import { isMenuKey } from "./menuKey";
import { Typeahead } from "./roving";
import { createListReorder } from "./listReorder";
import { lt } from "./listStrings";
import type { TextMark } from "./marks";
import { MarkedText } from "./MarkedText";
import { MOVE_KEYS, RowGrip } from "./RowGrip";
import { MoveAnnouncer } from "./SelectListBar";
import { ROW_HEIGHT, alignOf, drawnIndexes, listKeyAction, parentIndex, type ListKeyAction, scrollTopFor, selectionAfter, typeaheadAmong, windowOf } from "./virtual";

/** What the list draws of a row the caller holds. */
export interface RowInfo {
  key: string;
  label: string;
  /** Parts of the label drawn highlighted, checked (marks.ts `marksOf`). */
  marks?: readonly TextMark[];
  depth: number;
  /** Open or closed for a row with children; null for a leaf. */
  expanded: boolean | null;
  dim: boolean;
  icon: string | undefined;
  /** Colours the label. */
  tone?: Tone;
  /** A letter at the row's end, in its tone. */
  decoration?: { letter: string; tone: Tone; title: string | undefined };
  /** Cannot be chosen (`aria-disabled`); still focusable, and opened as the caller says. */
  disabled?: boolean;
}

export type SelectMods = Omit<Mods, "meta">;

/**
 * Inside a drawn row: whether it is the list's focused row. A button in a row (RemoteControls's
 * IconButton) is a tab stop only there, so Tab goes from the list to that row's buttons and the
 * list stays one stop; a press keeps focus where it was and never selects the row.
 */
export const RowContext = createContext<{ focused: () => boolean }>();

export interface VirtualListProps {
  label: string;
  /** A tree: rows have depth and may open; roles `tree` and `treeitem`. */
  tree: boolean;
  count: number;
  density: Density;
  multiselect: boolean;
  typeahead: boolean;
  selected: readonly string[];
  focusKey: string | undefined;
  scrollTo: ScrollTo | undefined;
  /** A unique prefix for the rows' DOM ids. */
  domId: string;
  /** Row `index` if the caller holds it; reactive. */
  row: (index: number) => RowInfo | undefined;
  /** The index of the held row `key`. */
  indexOfKey: (key: string) => number | undefined;
  /** The indexes the caller holds, for type-ahead. */
  held: () => readonly number[];
  /** Drawn after a row's label: its badges, its text, a rename field. */
  content?: (index: number) => JSX.Element;
  onRange: (from: number, to: number) => void;
  /** `via`: a left click, a key, or a right-click on a row not yet selected. */
  onSelect: (selected: string[], row: RowRef, mods: SelectMods, anchor: number | undefined, via: SelectVia) => void;
  onFocusKey: (key: string) => void;
  onActivate: (row: RowRef) => void;
  onToggle: (row: RowRef, expanded: boolean) => void;
  /** A right-click (`at` in window pixels), the Menu key or Shift+F10; `row` null off the rows. */
  onMenu: (row: RowRef | null, at: { x: number; y: number }, via: "mouse" | "key", from: HTMLElement | null) => void;
  /** A key the caller may take first (the view's `keys`); answer true when taken. */
  onKey?: (e: KeyboardEvent, row: RowRef | null) => boolean;
  /** Letters that match no held row: the caller searches on. */
  onTypeaheadMiss: (text: string, from: number) => void;
  /**
   * Rows move (a flat list only): a grip on each, a drag or Alt+↑/↓ asks to move `row` to index
   * `to`. The caller moves it, or not; the list focuses it once held at `to` (listReorder.ts).
   */
  onReorder?: (row: RowRef, to: number) => void;
  /** The focusable list element. */
  ref?: (el: HTMLDivElement) => void;
}

/**
 * How tall the list is at least: all its rows up to this. In a parent of definite height (a pane) it
 * fills it; in a page that scrolls, `100%` resolves to nothing and this is its height. A parent
 * that hands it the room left (a plugin tab, TAB_PAGE in ui/plugins/viewLook.ts) lowers it with
 * `--list-min`, so the list shrinks with the window instead of overflowing.
 */
const LIST_MIN = "var(--list-min, 24rem)";

const LIST = cx(
  "ui-virtual-list group/list relative flex-1 block-full overflow-auto overscroll-contain rounded-sm",
  "[contain:strict] focus-visible:outline-none",
);
const ROW = cx(
  "ui-virtual-row group/row absolute inset-x-0 flex items-center gap-1 pe-2 text-sm whitespace-nowrap cursor-default select-none",
  "hover:bg-surface-2 aria-selected:bg-accent-soft aria-selected:text-accent-text",
  "group-focus-visible/list:data-focused:outline-2 group-focus-visible/list:data-focused:outline-accent group-focus-visible/list:data-focused:outline-offset-[-2px]",
  "data-dim:opacity-55 [&_.ui-icon]:inline-4 [&_.ui-icon]:block-4",
  // A trailing button fits the row: 2 px short of its height, under regular width too, where the
  // library's 44px touch floor (look.ts's TOUCH) drew each over the next row's (QA at 400px: a tap
  // on a folder's Stage staged the file under it). No button covers a neighbour's.
  "[&_.ui-icon-button]:inline-[calc(var(--row-h)_-_2px)] [&_.ui-icon-button]:block-[calc(var(--row-h)_-_2px)]",
  "[&_.ui-icon-button]:min-block-0 [&_.ui-icon-button]:max-block-[calc(var(--row-h)_-_2px)]",
  FOCUS_INSET,
);
const CHEVRON = "flex-none inline-4 block-4 grid place-items-center text-muted rtl:-scale-x-100 data-open:rotate-90 rtl:data-open:-rotate-90";
const SKELETON = "absolute inset-x-0 flex items-center px-2";
const GRIP = "flex-none text-muted cursor-grab";
/**
 * A cramped row keeps a readable name (8 characters, or 40% of the row for a shorter one): the
 * trailing part gives way four times as fast, its texts (a file's +/−, a rename) shortening to an
 * ellipsis down to 3 characters, while its buttons and letters keep their size.
 */
export const ROW_NAME = "min-inline-[min(8ch,40%)] truncate";
export const ROW_TRAILING = cx(
  "ms-auto flex min-inline-min shrink-[4] items-center gap-1 ps-2 [&>.ui-text]:min-inline-[3ch]",
  // Clamped to one line, not `truncate`: a text that may break counts for one character in
  // `min-inline-min`, so the part stops shrinking at its buttons, never under them (they left the row).
  "[&>.ui-text]:line-clamp-1 [&>.ui-text]:break-all [&>.ui-text]:whitespace-normal",
);

/** The `aria-expanded` of a row: only a tree's rows that can open have one. */
function expandedAttr(tree: boolean, expanded: boolean | null): "true" | "false" | undefined {
  if (!tree || expanded === null) return undefined;
  return expanded ? "true" : "false";
}

export function VirtualList(props: VirtualListProps) {
  let list: HTMLDivElement | undefined;
  const rowHeight = () => ROW_HEIGHT[props.density];
  const [scrollTop, setScrollTop] = createSignal(0);
  const [viewport, setViewport] = createSignal(0);
  const [focusIndex, setFocusIndex] = createSignal(-1);
  const [anchor, setAnchor] = createSignal<number | null>(null);
  /** A key moved focus to a row not held yet: selected once it comes. */
  const [pending, setPending] = createSignal<{ index: number; mods: SelectMods; extend: boolean; via: SelectVia } | null>(null);
  /** A `focusKey` from the caller whose row is not held yet. */
  const [wantedKey, setWantedKey] = createSignal<string | null>(null);

  const win = createMemo(() => windowOf(scrollTop(), viewport(), rowHeight(), props.count));
  const drawn = createMemo(() => drawnIndexes(win(), props.count));
  // `selected` and `multiselect` are read in the key and click handlers through memos made here, in
  // the list's owner: a prop written as a condition (`selected={a() === null ? [] : [a()]}`) would
  // make a memo with no owner at each press (Solid: "computations created outside a `createRoot`").
  const selectedNow = createMemo(() => props.selected);
  const multiselectNow = createMemo(() => props.multiselect);
  const treeNow = createMemo(() => props.tree);
  const typeaheadNow = createMemo(() => props.typeahead);
  const selectedSet = createMemo(() => new Set(selectedNow()));
  const page = () => Math.max(1, Math.floor(viewport() / rowHeight()));

  // Ask for rows: on mount and when the range moves, at most once per frame (scroll is read per frame).
  // The caller's callbacks run untracked here and below: what they read is not the list's to follow.
  const range = createMemo(() => ({ from: win().from, to: win().to }), undefined, { equals: (a, b) => a.from === b.from && a.to === b.to });
  createEffect(() => { const r = range(); untrack(() => { props.onRange(r.from, r.to); }); });

  let frame = 0;
  const onScroll = () => {
    if (frame !== 0) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      if (list) setScrollTop(list.scrollTop);
    });
  };
  onMount(() => {
    if (!list) return;
    setViewport(list.clientHeight);
    const ro = new ResizeObserver(() => { if (list) setViewport(list.clientHeight); });
    ro.observe(list);
    onCleanup(() => { ro.disconnect(); });
  });
  onCleanup(() => { if (frame !== 0) cancelAnimationFrame(frame); });

  const reveal = (index: number, align: "start" | "center" | "nearest" = "nearest") => {
    if (!list) return;
    const top = scrollTopFor(index, align, list.scrollTop, list.clientHeight, rowHeight());
    if (top !== null) {
      list.scrollTop = top;
      setScrollTop(list.scrollTop);
    }
  };

  // The caller's focus: taken when its row is held, else when it comes.
  createEffect(on(() => props.focusKey, (key) => { setWantedKey(key ?? null); }));
  createEffect(() => {
    const key = wantedKey();
    if (key === null) return;
    const index = props.indexOfKey(key);
    if (index === undefined) return;
    untrack(() => {
      setWantedKey(null);
      if (index !== focusIndex()) {
        setFocusIndex(index);
        reveal(index);
      }
    });
  });
  // A `scrollTo` is followed once per `seq`.
  createEffect(on(() => props.scrollTo?.seq, () => {
    const to = props.scrollTo;
    if (to && Number.isInteger(to.index)) reveal(Math.min(Math.max(0, to.index), Math.max(0, props.count - 1)), alignOf(to.align));
  }));
  // Focus stays within the list when it shrinks.
  createEffect(() => { if (focusIndex() >= props.count) setFocusIndex(props.count - 1); });

  const ref = (index: number): RowRef | null => {
    const r = props.row(index);
    return r ? { key: r.key, index } : null;
  };

  const select = (index: number, mods: SelectMods, extend: boolean, via: SelectVia) => {
    const r = props.row(index);
    if (!r) {
      setPending({ index, mods, extend, via });
      return;
    }
    // A held row is chosen now: a row asked for earlier and not come yet is no longer wanted.
    setPending(null);
    const next = selectionAfter({
      selected: selectedNow(),
      anchor: anchor(),
      index,
      key: r.key,
      ctrl: mods.ctrl,
      shift: extend,
      multiselect: multiselectNow(),
      keyAt: (i) => props.row(i)?.key,
    });
    setAnchor(next.anchor);
    props.onSelect(next.selected, { key: r.key, index }, mods, extend ? next.anchor : undefined, via);
  };
  createEffect(() => {
    const p = pending();
    if (p === null || !props.row(p.index)) return;
    untrack(() => {
      setPending(null);
      props.onFocusKey(props.row(p.index)?.key ?? "");
      select(p.index, p.mods, p.extend, p.via);
    });
  });

  const focusTo = (index: number) => {
    // The focus moved on: a selection waiting for another row is dropped (a select after this sets it again).
    setPending(null);
    setFocusIndex(index);
    reveal(index);
    const r = props.row(index);
    if (r) props.onFocusKey(r.key);
  };

  const moves = () => props.onReorder !== undefined && !props.tree;
  const reorder = createListReorder({
    enabled: moves,
    count: () => props.count,
    indexOfKey: (key) => props.indexOfKey(key),
    onReorder: (row, to) => { props.onReorder?.(row, to); },
    landed: (index) => { focusTo(index); },
  });
  const hintId = () => `${props.domId}-move-hint`;

  const search = new Typeahead();
  const typeahead = (char: string) => {
    const typed = search.type(char);
    // A repeated single letter cycles through the rows that start with it.
    const from = typed.length === 1 ? focusIndex() : focusIndex() - 1;
    const labelAt = (i: number) => props.row(i)?.label ?? "";
    const hit = typeaheadAmong(props.held(), from, typed, labelAt);
    if (hit === null) {
      props.onTypeaheadMiss(typed, Math.max(0, focusIndex() + 1));
      return;
    }
    focusTo(hit);
    select(hit, { ctrl: false, shift: false, alt: false }, false, "key");
  };

  /** Left and right in a tree: open or close the row, step in to its first child, or out to its parent. */
  const treeKey = (e: KeyboardEvent, self: HTMLElement, at: number, r: RowInfo, mods: SelectMods) => {
    const forth = (e.key === "ArrowRight") !== (getComputedStyle(self).direction === "rtl");
    const go = (to: number) => { focusTo(to); select(to, mods, false, "key"); };
    if (forth) {
      if (r.expanded === false) props.onToggle({ key: r.key, index: at }, true);
      else if (r.expanded === true && at + 1 < props.count) go(at + 1);
    } else if (r.expanded === true) {
      props.onToggle({ key: r.key, index: at }, false);
    } else {
      const depthAt = (i: number) => props.row(i)?.depth;
      const up = parentIndex(at, depthAt);
      if (up !== null) go(up);
    }
  };


  const onKeyDown = (e: KeyboardEvent) => {
    const self = list;
    if (e.defaultPrevented || !self || e.target !== self) return;
    const at = focusIndex();
    const current = at >= 0 ? ref(at) : null;
    const take = () => { e.preventDefault(); e.stopPropagation(); };
    if (isMenuKey(e)) {
      take();
      const r = (self.querySelector<HTMLElement>(`[data-index="${String(at)}"]`) ?? self).getBoundingClientRect();
      props.onMenu(current, { x: r.left, y: r.bottom }, "key", self);
      return;
    }
    if (props.onKey?.(e, current)) { take(); return; }
    if (reorder.byKey(e, current)) { take(); return; }
    const action = listKeyAction({
      key: e.key, ctrl: e.ctrlKey, meta: e.metaKey, shift: e.shiftKey, alt: e.altKey,
      at, count: props.count, page: page(), tree: treeNow(), multiselect: multiselectNow(),
      typeahead: typeaheadNow(), held: current !== null, typing: search.typing(),
    });
    if (action === null) return;
    take();
    runKeyAction(action, e, self, at);
  };

  /** Does what `listKeyAction` decided for a key on the row at `at`. */
  const runKeyAction = (action: NonNullable<ListKeyAction>, e: KeyboardEvent, self: HTMLElement, at: number) => {
    const mods: SelectMods = { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey, alt: e.altKey };
    const r = props.row(at);
    switch (action.kind) {
      case "move":
        focusTo(action.to);
        if (action.select) select(action.to, mods, action.extend, "key");
        break;
      case "tree":
        if (r) treeKey(e, self, at, r, mods);
        break;
      case "activate":
        if (r) props.onActivate({ key: r.key, index: at });
        break;
      case "select":
        select(at, mods, action.extend, "key");
        break;
      case "typeahead":
        typeahead(e.key);
        break;
    }
  };

  const onRowClick = (index: number, e: MouseEvent) => {
    if (inControl(e)) return;
    const mods: SelectMods = { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey, alt: e.altKey };
    setPending(null);
    setFocusIndex(index);
    const r = props.row(index);
    if (r) props.onFocusKey(r.key);
    select(index, mods, multiselectNow() && e.shiftKey, "click");
  };
  const onRowMenu = (index: number, e: MouseEvent) => {
    if (inControl(e) || inOwnMenu(e)) return;
    e.preventDefault();
    e.stopPropagation();
    const r = props.row(index);
    if (!r) return;
    setFocusIndex(index);
    props.onFocusKey(r.key);
    if (!selectedSet().has(r.key)) select(index, { ctrl: false, shift: false, alt: false }, false, "menu");
    props.onMenu({ key: r.key, index }, { x: e.clientX, y: e.clientY }, "mouse", list ?? null);
  };

  /** A list focused with no row focused yet lands on its first drawn row. */
  const onListFocus = () => {
    if (focusIndex() >= 0 || props.count <= 0) return;
    const first = win().first;
    const r = props.row(first);
    if (!r) return;
    setFocusIndex(first);
    props.onFocusKey(r.key);
  };
  /** The context menu of the empty part of the list. */
  const onListMenu = (e: MouseEvent) => {
    // A right-click in a row's element that declares its own menu is that menu's (the row left it too).
    if (e.defaultPrevented || inControl(e) || inOwnMenu(e)) return;
    e.preventDefault();
    props.onMenu(null, { x: e.clientX, y: e.clientY }, "mouse", list ?? null);
  };

  const activeId = () => {
    const at = focusIndex();
    return at >= 0 && props.row(at) && drawn().includes(at) ? `${props.domId}-row-${String(at)}` : undefined;
  };

  return (
    <>
    <div
      ref={(el) => { list = el; props.ref?.(el); }}
      class={LIST}
      role={props.tree ? "tree" : "listbox"}
      aria-label={props.label}
      aria-multiselectable={props.multiselect ? "true" : undefined}
      aria-activedescendant={activeId()}
      aria-describedby={moves() ? hintId() : undefined}
      aria-keyshortcuts={moves() ? MOVE_KEYS : undefined}
      tabIndex={0}
      style={{ "min-block-size": `min(${String(Math.max(1, props.count) * rowHeight())}px, ${LIST_MIN})` }}
      data-key-scope="list"
      onScroll={onScroll}
      onKeyDown={onKeyDown}
      onFocus={onListFocus}
      onContextMenu={onListMenu}
      {...reorder.drag.handlers}
    >
      {/* `relative`: the rows are placed in it, so a padding of the list (a plugin pane's, SCROLL_AT_EDGE) insets them. */}
      <div class="relative" style={{ "block-size": `${String(props.count * rowHeight())}px` }} aria-hidden={props.count === 0 ? "true" : undefined}>
        <For each={drawn()}>
          {(index) => (
            <Show
              when={props.row(index)}
              fallback={
                <div class={SKELETON} aria-hidden="true" data-placeholder="" style={{ "inset-block-start": `${String(index * rowHeight())}px`, "block-size": `${String(rowHeight())}px` }}>
                  <span class="block block-2 inline-[40%] rounded-sm bg-surface-2" />
                </div>
              }
            >
              {(r) => (
                <div
                  id={`${props.domId}-row-${String(index)}`}
                  class={ROW}
                  role={props.tree ? "treeitem" : "option"}
                  aria-selected={selectedSet().has(r().key) ? "true" : "false"}
                  aria-level={props.tree ? r().depth + 1 : undefined}
                  aria-expanded={expandedAttr(props.tree, r().expanded)}
                  aria-setsize={props.count}
                  aria-posinset={index + 1}
                  data-index={index}
                  data-key={r().key}
                  data-focused={focusIndex() === index ? "" : undefined}
                  data-dim={r().dim ? "" : undefined}
                  aria-disabled={r().disabled === true ? "true" : undefined}
                  style={{
                    "inset-block-start": `${String(index * rowHeight())}px`,
                    "block-size": `${String(rowHeight())}px`,
                    "--row-h": `${String(rowHeight())}px`,
                    "padding-inline-start": `calc(${String(r().depth)} * 0.75rem + 0.25rem)`,
                  }}
                  onClick={(e) => { if (!reorder.drag.takeClick()) onRowClick(index, e); }}
                  onDblClick={(e) => { if (!inControl(e)) props.onActivate({ key: r().key, index }); }}
                  onContextMenu={(e) => { onRowMenu(index, e); }}
                >
                  <Show when={moves()}><RowGrip class={GRIP} /></Show>
                  <Show when={props.tree}>
                    <span
                      class={CHEVRON}
                      aria-hidden="true"
                      data-open={r().expanded === true ? "" : undefined}
                      onClick={(e) => {
                        const open = r().expanded;
                        if (open === null) return;
                        e.stopPropagation();
                        setFocusIndex(index);
                        props.onFocusKey(r().key);
                        props.onToggle({ key: r().key, index }, !open);
                      }}
                    >
                      <Show when={r().expanded !== null}><Icon name="chevron-right" /></Show>
                    </span>
                  </Show>
                  <Show when={r().icon}>{(name) => <Icon name={name()} />}</Show>
                  <span class={cx(ROW_NAME, r().tone && TONE_TEXT[r().tone as Tone])} data-tone={r().tone} data-row-part="name"><MarkedText text={r().label} marks={r().marks} /></span>
                  <span class={ROW_TRAILING} data-row-part="trailing">
                    <RowContext.Provider value={{ focused: () => focusIndex() === index }}>{props.content?.(index)}</RowContext.Provider>
                    <Show when={r().decoration}>
                      {(d) => (
                        <span class={cx("flex-none text-xs font-semibold", TONE_TEXT[d().tone])} data-row-decoration={d().letter} title={d().title}>
                          {d().letter}
                        </span>
                      )}
                    </Show>
                  </span>
                </div>
              )}
            </Show>
          )}
        </For>
      </div>
    </div>
    <Show when={moves()}>
      <MoveAnnouncer id={hintId()} said={reorder.said()} hint={lt("row.moveHint")} />
    </Show>
    </>
  );
}
