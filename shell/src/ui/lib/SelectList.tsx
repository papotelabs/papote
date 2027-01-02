// `SelectList`: a list of the caller's items, each drawn by the caller (`children`, as `<For>`),
// with a selection of several (a `listbox`, `aria-multiselectable`). A plain click selects one item
// and sets the anchor; Ctrl (Cmd on macOS) + click toggles one; Shift + click takes the range from
// the anchor. Keys: ↑ ↓ Home End Page Up/Down move focus without selecting, Shift extends the range,
// Space toggles (Shift + Space takes the range), Ctrl/Cmd + A selects all, Escape clears, Enter
// activates. Activation (`onActivate`) is apart from selection: Enter, and a plain double-click
// (`activateOn: "double-click"`, the default; a click only selects) or a plain click (`"click"`,
// which selects and activates once; a double-click then activates once, not twice). A click with a
// modifier, one on a control in the row, one that ends a drag and a right-click never activate.
// A right-click, the Menu key or
// Shift+F10 opens the caller's menu (`onMenu`), selecting the item first when it was not.
//
// Rows that hold controls of their own (an option may hold none) take `treegrid`: the same list drawn
// as a treegrid's rows, groups and levels (SelectListTypes.ts).
// Items may come in groups, each under a label (`role="group"`). One item takes focus at a time
// (roving tabindex), so focus can go back to a row (a menu's closing). Not virtual: every item is
// drawn, for lists of tens to a few hundred rows of any height; VirtualList is the long list's.
// The selection is the caller's (`selected` + `onSelectionChange`) or, without `selected`, its own.
// A row drawn again under the same key (its group a new object) keeps the focus.
//
// Three things the caller may turn on, each off by default; with any of them the list sits in a
// frame (which takes `class`) with its controls around the listbox:
// - Sorting (`sortOptions`): a sort menu above; a group's items sort within it. Selection, anchor
//   and focus are keys, so they survive a re-sort. A new sort goes back to the first page.
// - Pages (`pageSize`): the pages cut the list's flat order, a group's label repeated on each page
//   it reaches. Focus stays on the page; Page Down on its last row turns to the next (Page Up on the
//   first, back). The selection spans pages: Ctrl+A and a Shift range take rows of every page.
// - Moving rows (`onReorder`), while no sort is in force: drag a row, or Alt+↑/↓; the selected rows
//   move together when the row is one of them. The caller applies the move; a live region says it.

import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, splitProps, untrack } from "solid-js";
import { applyMove, compareOf, dropTarget, focusTarget, groupSlices, pageOf, pageWindow, sortItems, stepTarget, type ReorderTarget, type SortState } from "./listOrder";
import { createProgressiveHold } from "./progressive";
import type { ActivateVia, SelectListProps, SelectListRow } from "./SelectListTypes";
import { classes, cx, inControl, inOwnMenu } from "./native";
import { ltCount } from "./listStrings";
import { ROW_LINKS } from "./linkLook";
import { FOCUS_INSET, TOUCH } from "./look";
import { createRowDrag } from "./rowDrag";
import { NO_SELECTION, extend, inListOrder, pick, sameKeys, selectAll, type PickMods, type Selection } from "./selection";
import { MoveAnnouncer, Pager, SortMenu } from "./SelectListBar";
import { isMenuKey } from "./menuKey";
import { useKeptScroll } from "./keptScroll";

const LIST = "ui-select-list flex flex-col gap-[2px] min-block-0 overflow-y-auto overscroll-contain";
/** The frame of a list with a sort menu, pages or moving rows: the list takes the room left. */
const FRAME = "ui-select-list-frame flex flex-col gap-1 min-block-0";
const LIST_IN_FRAME = "flex-1";
const GROUP = "ui-select-group flex flex-col gap-[2px]";
const GROUP_LABEL = "ui-select-group-label flex items-center gap-2 px-2 pbs-3 pbe-1 text-xs font-bold text-muted";
/**
 * A row: hovered, selected (the accent's tint) or current (the accent's line too, as a list's open
 * item). A drag draws itself (dragGhost.ts). Never shrunk: in a list lower than its rows, which
 * scrolls, the touch size's minimum height would else let a row be squeezed under its content.
 * A link in it is its title (ROW_LINKS).
 */
const ITEM = cx(
  "ui-select-item flex inline-full flex-none cursor-default items-start rounded-md border border-transparent px-[0.6rem] py-[0.55rem] text-start select-none",
  "not-aria-selected:hover:border-border not-aria-selected:hover:bg-bg aria-selected:bg-accent-soft",
  "aria-[current=true]:border-accent-line aria-[current=true]:bg-accent-soft",
  ROW_LINKS,
  FOCUS_INSET,
  TOUCH,
);
const REORDER_KEYS = "Alt+ArrowUp Alt+ArrowDown";
/** A treegrid row's one cell: the row's content laid out as the row would lay it. */
const CELL = "flex min-inline-0 flex-1 items-start";
/** The roles of the list, a row and a group: a listbox's, or a treegrid's (`treegrid`). */
const LIST_ROLES = { list: "listbox", row: "option", group: "group" } as const;
const GRID_ROLES = { list: "treegrid", row: "row", group: "rowgroup" } as const;
/** What a row is, for the drag: either kind, with its key. */
const ROW_ITEM = '[role="option"][data-key], [role="row"][data-key]';
/** Rows drawn at mount (about two screens), so a list shown again appears at once; the rest follows in idle chunks. */
export const FIRST_ROWS = 40;
/** Rows added per idle step. */
const ROW_CHUNK = 40;

export type { ActivateVia, SelectListProps, SelectListRow };

export function SelectList<T, G = never>(props: SelectListProps<T, G>) {
  const [own, rest] = splitProps(props, [
    "label", "items", "groups", "groupItems", "groupLabel", "itemKey", "children", "multiple", "selected",
    "onSelectionChange", "onActivate", "activateOn", "current", "onMenu", "onKeyDown", "class",
    "sortOptions", "sort", "onSortChange", "sortMenu", "arrange", "movable", "onExpand", "pageSize", "page", "onPageChange", "onReorder", "reorderAcrossGroups", "manualOrder", "treegrid", "keep",
  ]);
  const keptRef = useKeptScroll(() => own.keep);
  const roles = () => (own.treegrid ? GRID_ROLES : LIST_ROLES);
  const uid = createUniqueId();
  const listId = () => rest.id ?? `${uid}-list`;
  let root: HTMLDivElement | undefined;
  const rows = new Map<string, HTMLElement>();
  const multiple = () => own.multiple !== false;
  /** Numbers the groups' label ids, unique as groups come and go. */
  let groupSeq = 0;

  const [innerSort, setInnerSort] = createSignal<SortState | null>(null);
  const sort = () => (own.sort !== undefined ? own.sort : innerSort());
  const sortOption = createMemo(() => {
    const s = sort();
    return s === null ? undefined : own.sortOptions?.find((o) => o.id === s.id);
  });
  const ordered = (items: readonly T[]) => {
    const sorted = sortItems(items, compareOf(sortOption(), items), sort()?.direction ?? "ascending");
    return own.arrange ? own.arrange(sorted) : sorted;
  };
  /** Each group with its items, in the order shown; null when not grouped. */
  const grouped = createMemo(() => {
    const groups = own.groups;
    const of = own.groupItems;
    return groups && of ? groups.map((g): [G, readonly T[]] => [g, ordered(of(g))]) : null;
  });
  const flat = createMemo<readonly T[]>(() => grouped()?.flatMap(([, items]) => items) ?? ordered(own.items ?? []));
  const keys = createMemo(() => flat().map((item) => own.itemKey(item)));
  const indexOf = createMemo(() => new Map(keys().map((k, i) => [k, i])));

  const [innerPage, setInnerPage] = createSignal(0);
  const win = createMemo(() => pageWindow(keys().length, own.pageSize, own.page ?? innerPage()));
  const setPage = (to: number) => {
    const next = pageWindow(keys().length, own.pageSize, to).page;
    if (next === win().page) return;
    if (own.page === undefined) setInnerPage(next);
    own.onPageChange?.(next);
  };
  const onPage = (index: number | undefined) => index !== undefined && index >= win().from && index < win().to;
  // Only the rows of the first page past the first ones are held: other pages draw when turned to.
  const initialHeld = untrack(() => Math.max(0, win().to - win().from - FIRST_ROWS));
  const hold = createProgressiveHold(initialHeld, { chunk: ROW_CHUNK });
  createEffect(on(() => win().page, () => { hold.showAll(); }, { defer: true }));
  /** The end of the rows drawn so far: the page's, once the rows held back are released. */
  const drawnTo = () => (hold.held() === 0 ? win().to : Math.min(win().to, win().from + FIRST_ROWS + (initialHeld - hold.held())));
  /** The page window as far as it is drawn; the rest of the list reasons on `win()`. */
  const drawnWin = () => ({ ...win(), to: drawnTo() });
  const pageItems = createMemo(() => flat().slice(win().from, drawnTo()));
  /** The groups the page shows (all of them without pages, the empty ones too), each with its rows drawn there. */
  const pageGroups = createMemo(() => {
    const all = grouped() ?? [];
    const slices = groupSlices(all.map(([, items]) => items.length), drawnWin());
    const paged = own.pageSize !== undefined;
    return all.flatMap(([g, items], i): [G, readonly T[]][] => {
      const [from, to] = slices[i] ?? [0, 0];
      return paged && from === to ? [] : [[g, items.slice(from, to)]];
    });
  });
  /** The groups drawn, as the caller's objects, so a group keeps its drawing while its rows change. */
  const shownGroups = createMemo(() => pageGroups().map(([g]) => g));
  const rowsOfGroup = createMemo(() => new Map(pageGroups()));
  const changeSort = (next: SortState | null) => {
    if (own.sort === undefined) setInnerSort(next);
    own.onSortChange?.(next);
    setPage(0);
  };

  const [inner, setInner] = createSignal<Selection>(NO_SELECTION);
  const [anchor, setAnchor] = createSignal<string | null>(null);
  /** The selection as drawn: the caller's or the list's own, without the keys no longer listed. */
  const selected = createMemo(() => inListOrder(keys(), own.selected ?? inner().selected), [], { equals: sameKeys });
  const selectedSet = createMemo(() => new Set(selected()));
  const state = (): Selection => ({ selected: selected(), anchor: anchor() });
  const apply = (next: Selection) => {
    setAnchor(next.anchor);
    if (sameKeys(next.selected, selected())) return;
    if (own.selected === undefined) setInner(next);
    own.onSelectionChange?.([...next.selected]);
  };

  const [focusKey, setFocusKey] = createSignal<string | null>(null);
  /** The tab stop, on the page shown: the item last focused, else the first selected, else the first. */
  const tabKey = createMemo(() => {
    const f = focusKey();
    if (f !== null && onPage(indexOf().get(f))) return f;
    return selected().find((k) => onPage(indexOf().get(k))) ?? keys()[win().from] ?? null;
  });
  // The tab stop must be a drawn row, or Tab skips the list: a selected row far down is drawn at once.
  createEffect(() => {
    const key = tabKey();
    const at = key === null ? undefined : indexOf().get(key);
    if (at !== undefined && at >= drawnTo()) hold.showAll();
  });
  /** Focus on row `index`, turning to its page first; the row may be drawn only after the turn. */
  const focusAt = (index: number) => {
    const key = keys()[index];
    if (key === undefined) return;
    setPage(pageOf(index, own.pageSize));
    setFocusKey(key);
    if (index >= drawnTo()) hold.showAll();
    const show = () => {
      const el = rows.get(key);
      el?.focus();
      el?.scrollIntoView({ block: "nearest" });
    };
    if (rows.has(key)) show();
    else queueMicrotask(show);
  };
  /** Focus back on `key`'s row when focus fell to the page as its row went. */
  const refocus = (key: string) => {
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (lost) rows.get(key)?.focus();
  };
  /** Rows in view, for Page Up and Page Down. */
  const rowsInView = (key: string | null) => {
    const el = key === null ? undefined : rows.get(key);
    const h = el?.offsetHeight ?? 0;
    return root && h > 0 ? Math.max(1, Math.floor(root.clientHeight / h)) : 10;
  };
  const modsOf = (e: MouseEvent | KeyboardEvent): PickMods => ({ toggle: e.ctrlKey || e.metaKey, range: e.shiftKey });

  const reorderable = () => own.onReorder !== undefined && sort() === null;
  const across = () => own.reorderAcrossGroups === true;
  /** The keys of each group in the caller's order (one group when flat): what a move is computed over. */
  const orderGroups = (): string[][] => {
    const groups = own.groups;
    const of = own.groupItems;
    const mayMove = (item: T) => own.movable?.(item) !== false;
    if (groups && of) return groups.map((g) => of(g).filter(mayMove).map((item) => own.itemKey(item)));
    return [(own.items ?? []).filter(mayMove).map((item) => own.itemKey(item))];
  };
  /** The movable keys of the rows shown, in the order shown. */
  const movableShown = () => {
    const may = new Set(orderGroups().flat());
    return keys().filter((k) => may.has(k));
  };
  /** A row moves with the rest of the selection (its movable rows) when it is selected, else alone. */
  const movedWith = (key: string) => {
    const may = new Set(orderGroups().flat());
    return selectedSet().has(key) && may.has(key) ? selected().filter((k) => may.has(k)) : [key];
  };
  const [said, setSaid] = createSignal("");
  /**
   * The row to keep focus on once the caller has applied a move, and the order the move gives. Only
   * the next change of the keys is looked at, and only when it is that order: a caller that ignored
   * the move, then a later change (a new item), must not pull the focus back to the row.
   */
  let follow: { key: string; order: readonly string[] } | null = null;
  const reorder = (moved: string[], to: ReorderTarget) => {
    const after = applyMove(orderGroups(), moved, to).flat();
    const first = moved[0] ?? "";
    setSaid(ltCount("moved", moved.length, { position: after.indexOf(first) + 1, total: after.length }));
    const focused = tabKey();
    follow = focused === null ? null : { key: focused, order: after };
    own.onReorder?.(moved, to);
  };
  createEffect(on(keys, () => {
    const wanted = follow;
    follow = null;
    const now = movableShown();
    if (wanted === null || now.length !== wanted.order.length || now.some((k, i) => k !== wanted.order[i])) return;
    const at = indexOf().get(wanted.key);
    const active = document.activeElement;
    if (at !== undefined && (active === null || active === document.body || root?.contains(active) === true)) focusAt(at);
  }, { defer: true }));
  const drag = createRowDrag({
    item: ROW_ITEM,
    enabled: reorderable,
    moving: movedWith,
    target: (moved, over, side) => dropTarget(orderGroups(), moved, over, side, across()),
    drop: reorder,
  });

  const clickOpens = () => own.activateOn === "click";
  const modified = (e: MouseEvent) => e.ctrlKey || e.metaKey || e.shiftKey || e.altKey;
  const onItemClick = (item: T, e: MouseEvent) => {
    if (drag.takeClick() || inControl(e)) return;
    const key = own.itemKey(item);
    const index = indexOf().get(key);
    if (index === undefined) return;
    setFocusKey(key);
    const mods = modsOf(e);
    apply(pick(keys(), state(), index, mods, multiple()));
    // A double-click's second click (`detail` 2) opens nothing more: the first one did.
    if (clickOpens() && !modified(e) && e.detail <= 1) own.onActivate?.(item, "click");
  };
  /** A plain double-click opens the item, unless a plain click already does. */
  const onItemDoubleClick = (item: T, e: MouseEvent) => {
    if (clickOpens() || inControl(e) || modified(e)) return;
    own.onActivate?.(item, "click");
  };
  const openMenu = (item: T, at: { x: number; y: number }, row: HTMLElement) => {
    const key = own.itemKey(item);
    const index = indexOf().get(key);
    setFocusKey(key);
    row.focus();
    if (index !== undefined && !selectedSet().has(key)) apply(pick(keys(), state(), index, { toggle: false, range: false }, multiple()));
    own.onMenu?.(item, at, row);
  };
  const onItemMenu = (item: T, e: MouseEvent & { currentTarget: HTMLElement }) => {
    if (!own.onMenu || inControl(e) || inOwnMenu(e)) return;
    e.preventDefault();
    openMenu(item, { x: e.clientX, y: e.clientY }, e.currentTarget);
  };

  const taking = (e: KeyboardEvent) => () => { e.preventDefault(); e.stopPropagation(); };
  /** The menu key opens the menu of the row with the focus. */
  const menuByKey = (key: string | null, item: T | undefined, take: () => void) => {
    const row = key === null ? undefined : rows.get(key);
    if (item === undefined || !row || !own.onMenu) return;
    take();
    const box = row.getBoundingClientRect();
    openMenu(item, { x: box.left, y: box.bottom }, row);
  };
  /** Ctrl, or Cmd on macOS. */
  const isCtrl = (e: KeyboardEvent) => e.ctrlKey || e.metaKey;
  /** Alt with an arrow moves the row with the focus; any other Alt key is not the list's. */
  const reorderByKey = (e: KeyboardEvent, key: string | null, take: () => void) => {
    if (key === null || !reorderable() || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    take();
    const moved = movedWith(key);
    const to = stepTarget(orderGroups(), moved, e.key === "ArrowUp" ? -1 : 1, across());
    if (to) reorder(moved, to);
  };
  /** Enter opens and Space picks the row with the focus. */
  const actOnKey = (e: KeyboardEvent, item: T, at: number, take: () => void) => {
    if (e.key === "Enter" && !isCtrl(e) && !e.shiftKey) {
      take();
      own.onActivate?.(item, "key");
    } else if (e.key === " ") {
      take();
      apply(pick(keys(), state(), at, { toggle: !e.shiftKey, range: e.shiftKey }, multiple()));
    }
  };
  /** Select all and Escape, the keys that change the selection without moving the focus. */
  const selectByKey = (e: KeyboardEvent, take: () => void): boolean => {
    if (isCtrl(e) && !e.shiftKey && e.key.toLowerCase() === "a" && multiple()) {
      take();
      apply(selectAll(keys(), state()));
      return true;
    }
    if (e.key === "Escape" && selected().length > 0) {
      take();
      apply(NO_SELECTION);
      return true;
    }
    return false;
  };

  /** ArrowRight and ArrowLeft expand and collapse the row with the focus (a tree's parent); focus may go to its parent. */
  const expandByKey = (e: KeyboardEvent, item: T | undefined, take: () => void): boolean => {
    if (!own.onExpand || item === undefined || e.shiftKey || isCtrl(e)) return false;
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return false;
    const to = own.onExpand(item, e.key === "ArrowRight" ? "expand" : "collapse");
    if (to === null || to === undefined) return false;
    take();
    const at = indexOf().get(to);
    if (at !== undefined && to !== own.itemKey(item)) focusAt(at);
    return true;
  };

  const onKey = (e: KeyboardEvent) => {
    own.onKeyDown?.(e);
    // The Menu key on an element of the row that declares its own menu (a pill) is that menu's:
    // the shell's listener opens it, not the row's.
    if (e.defaultPrevented || inControl(e) || (isMenuKey(e) && inOwnMenu(e))) return;
    const key = tabKey();
    const at = key === null ? -1 : indexOf().get(key) ?? -1;
    const item = flat()[at];
    const take = taking(e);
    if (isMenuKey(e)) menuByKey(key, item, take);
    else if (e.altKey) reorderByKey(e, key, take);
    else if (!selectByKey(e, take)) {
      if (expandByKey(e, item, take)) return;
      const to = focusTarget(e.key, at, win(), keys().length, rowsInView(key));
      if (to !== null) {
        take();
        focusAt(to);
        if (e.shiftKey) apply(extend(keys(), state(), at, to, multiple()));
      } else if (item !== undefined) actOnKey(e, item, at, take);
    }
  };

  const option = (item: T) => {
    const key = () => own.itemKey(item);
    const isSelected = () => selectedSet().has(key());
    const focused = () => tabKey() === key();
    const content = () => own.children(item, { selected: isSelected, focused });
    return (
      <div
        ref={(el) => {
          const k = own.itemKey(item);
          rows.set(k, el);
          onCleanup(() => {
            if (rows.get(k) === el) rows.delete(k);
            // A row drawn again (its group is a new object) takes the focus its old drawing had.
            if (document.activeElement === el) queueMicrotask(() => { refocus(k); });
          });
        }}
        class={ITEM}
        role={roles().row}
        tabindex={focused() ? 0 : -1}
        aria-selected={isSelected() ? "true" : "false"}
        aria-current={own.current?.(item) === true ? "true" : undefined}
        aria-level={own.treegrid?.level(item)}
        aria-expanded={own.treegrid?.expanded(item)}
        data-key={key()}
        onClick={(e) => { onItemClick(item, e); }}
        onDblClick={(e) => { onItemDoubleClick(item, e); }}
        onContextMenu={(e) => { onItemMenu(item, e); }}
        onFocus={() => { setFocusKey(key()); }}
      >
        <Show when={own.treegrid} fallback={content()}><div class={CELL} role="gridcell">{content()}</div></Show>
      </div>
    );
  };

  const hintId = `${uid}-move-hint`;
  const listbox = (placement: string | undefined) => (
    <div
      {...rest}
      {...drag.handlers}
      ref={(el) => {
        root = el;
        keptRef(el);
        if (typeof rest.ref === "function") rest.ref(el);
      }}
      id={listId()}
      class={classes(LIST, placement)}
      role={roles().list}
      aria-label={own.label}
      aria-multiselectable={multiple() ? "true" : undefined}
      aria-describedby={reorderable() ? cx(rest["aria-describedby"], hintId) : rest["aria-describedby"]}
      aria-keyshortcuts={reorderable() ? REORDER_KEYS : undefined}
      onKeyDown={onKey}
    >
      <Show when={own.groups} fallback={<For each={pageItems()}>{option}</For>}>
        <For each={shownGroups()}>
          {(group) => {
            groupSeq += 1;
            const labelId = `${uid}-g${String(groupSeq)}`;
            return (
              <div class={GROUP} role={roles().group} aria-labelledby={labelId}>
                {/* A treegrid's group label is its header row's one cell. */}
                <Show when={own.treegrid} fallback={<div class={GROUP_LABEL} id={labelId}>{own.groupLabel?.(group)}</div>}>
                  <div class="contents" role="row"><div class={GROUP_LABEL} id={labelId} role="rowheader">{own.groupLabel?.(group)}</div></div>
                </Show>
                <For each={rowsOfGroup().get(group) ?? []}>{option}</For>
              </div>
            );
          }}
        </For>
      </Show>
    </div>
  );

  const framed = () => (own.sortOptions?.length ?? 0) > 0 || own.pageSize !== undefined || own.onReorder !== undefined;
  return (
    <Show when={framed()} fallback={listbox(own.class)}>
      <div class={classes(FRAME, own.class)}>
        <Show when={(own.sortOptions?.length ?? 0) > 0 && own.sortMenu !== "none"}>
          <SortMenu options={own.sortOptions ?? []} sort={sort()} onChange={changeSort} controls={listId()} manualOrder={own.manualOrder ?? own.onReorder !== undefined} />
        </Show>
        {listbox(LIST_IN_FRAME)}
        <Show when={own.pageSize !== undefined}>
          <Pager page={win().page} count={win().count} onChange={setPage} controls={listId()} />
        </Show>
        <Show when={own.onReorder !== undefined}>
          <MoveAnnouncer id={hintId} said={said()} />
        </Show>
      </div>
    </Show>
  );
}
