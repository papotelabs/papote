// What SelectList draws around its rows when the caller asks for it: the sort menu above (a
// Button opening a Menu of check items; a caller may draw it elsewhere, SelectList's `sortMenu`)
// and the pager below (Previous, "Page x of y", Next). Both sit outside the listbox, whose
// children may only be options and groups.

import { For, Show, createSignal } from "solid-js";
import { Button, IconButton } from "./Button";
import type { SortDirection, SortOption, SortState } from "./listOrder";
import { lt } from "./listStrings";
import { Menu, MenuDivider, MenuItem } from "./Menu";

const BAR = "ui-select-list-bar flex flex-wrap items-center justify-end gap-1";
const PAGER = "ui-select-list-pager flex flex-wrap items-center justify-center gap-2 text-xs text-muted";
/** A chevron points back or forth in the reading direction. */
const MIRROR = "rtl:[&_.ui-icon]:-scale-x-100";

const DIRECTION_ICON: Record<SortDirection, string> = { ascending: "arrow-up", descending: "arrow-down" };

export interface SortMenuProps<T> {
  options: readonly SortOption<T>[];
  sort: SortState | null;
  onChange: (sort: SortState | null) => void;
  /** The list it sorts (`aria-controls`). */
  controls: string;
  /** The order with no sort is the person's own, "manual order" (they move the rows); else the caller's, "default order". */
  manualOrder?: boolean;
  /** An icon button, its words in its name and tooltip alone (a narrow head); else the icon and the sort's name. */
  iconOnly?: boolean;
}

export function SortMenu<T>(props: SortMenuProps<T>) {
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  const active = () => {
    const s = props.sort;
    return s === null ? undefined : props.options.find((o) => o.id === s.id);
  };
  const direction = (): SortDirection => props.sort?.direction ?? "ascending";
  /** The order with no sort in force: the person's own, or the caller's. */
  const unsorted = () => (props.manualOrder === true ? "sort.manual" : "sort.default");
  const label = () => {
    const o = active();
    return o ? lt("sort.button", { name: o.label, direction: lt(`sort.${direction()}`) }) : lt(`${unsorted()}.button`);
  };
  const icon = () => (active() ? DIRECTION_ICON[direction()] : "arrow-up-down");
  const choose = (id: string) => { props.onChange({ id, direction: direction() }); };
  const turn = (to: SortDirection) => {
    const s = props.sort;
    if (s !== null) props.onChange({ id: s.id, direction: to });
  };
  return (
    <div class={BAR}>
      <Show
        when={props.iconOnly === true}
        fallback={
          <Button
            ref={setAnchor}
            emphasis="low"
            icon={icon()}
            label={label()}
            aria-controls={props.controls}
            data-sort={props.sort?.id ?? ""}
            onPress={() => setOpen((o) => !o)}
          >
            {active()?.label ?? lt("sort.menu")}
          </Button>
        }
      >
        <IconButton
          ref={setAnchor}
          icon={icon()}
          label={label()}
          aria-controls={props.controls}
          data-sort={props.sort?.id ?? ""}
          onPress={() => setOpen((o) => !o)}
        />
      </Show>
      <Menu open={open()} anchor={anchor()} label={lt("sort.menu")} onClose={() => setOpen(false)}>
        <MenuItem label={lt(unsorted())} data-sort-none="" checked={props.sort === null} onSelect={() => { props.onChange(null); }} />
        <For each={props.options}>
          {(o) => <MenuItem label={o.label} checked={props.sort?.id === o.id} onSelect={() => { choose(o.id); }} />}
        </For>
        <MenuDivider />
        <For each={["ascending", "descending"] as const}>
          {(d) => (
            <MenuItem
              label={lt(`sort.${d}`)}
              icon={DIRECTION_ICON[d]}
              checked={props.sort !== null && direction() === d}
              disabled={props.sort === null}
              onSelect={() => { turn(d); }}
            />
          )}
        </For>
      </Menu>
    </div>
  );
}

export interface PagerProps {
  /** 0-based. */
  page: number;
  count: number;
  onChange: (page: number) => void;
  controls: string;
}

export function Pager(props: PagerProps) {
  return (
    <nav class={PAGER} aria-label={lt("pages")}>
      <IconButton
        icon="chevron-left"
        size="small"
        class={MIRROR}
        label={lt("page.previous")}
        aria-controls={props.controls}
        disabled={props.page <= 0}
        onPress={() => { props.onChange(props.page - 1); }}
      />
      <span aria-live="polite" data-page={props.page}>{lt("page", { page: props.page + 1, count: props.count })}</span>
      <IconButton
        icon="chevron-right"
        size="small"
        class={MIRROR}
        label={lt("page.next")}
        aria-controls={props.controls}
        disabled={props.page >= props.count - 1}
        onPress={() => { props.onChange(props.page + 1); }}
      />
    </nav>
  );
}

/** Read by assistive software alone: the reorder keys' hint (the list's description) and what a move did. */
export function MoveAnnouncer(props: { id: string; said: string; hint?: string }) {
  return (
    <>
      <p hidden id={props.id}>{props.hint ?? lt("move.hint")}</p>
      <p class="sr-only" role="status" aria-live="polite">
        <Show when={props.said}>{props.said}</Show>
      </p>
    </>
  );
}
