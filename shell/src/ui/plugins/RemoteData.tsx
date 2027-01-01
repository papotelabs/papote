// The bridge of the data-display family: `ui-kv`, `ui-stat`, `ui-card`, `ui-findings`,
// `ui-file-icon` and `ui-item-list` read their node's props into the library's drawing
// (ui/lib/data, ui/lib/SelectList). `ui-findings` sends `open`; `ui-item-list` sends `select`,
// `activate`, `sort`, `page` and `reorder`, each only when the view listens.

import { For, Show, createMemo } from "solid-js";
import type { ItemSort } from "@papote/plugin";
import { textOf, toneOf } from "../../plugins/components";
import type { ElementNode } from "../../plugins/tree";
import { Card as LibCard, FileIcon as LibFileIcon, Findings as LibFindings, Kv as LibKv, KvItem as LibKvItem, Stat as LibStat } from "../lib/data/DataDisplay";
import { ITEM_LIST } from "../lib/data/dataLook";
import { compareSortKeys, findingGroupsOf, itemSortOf, itemSortOptionsOf, sortKeyOf, trendOf } from "../lib/data/dataModel";
import { Icon } from "../lib/Icon";
import { marksOf } from "../lib/marks";
import { MarkedText } from "../lib/MarkedText";
import { SelectList } from "../lib/SelectList";
import type { SortOption, SortState } from "../lib/listOrder";
import { cx } from "../lib/native";
import { flag, keepOf, type Ctx, type Part } from "./remoteCtx";
import { RemoteChildren, drawnTags } from "./RemoteNodes";

const elementsOf = (ctx: Ctx, ids: readonly string[], tag: string): ElementNode[] =>
  ids.flatMap((id) => {
    const n = ctx.rt.tree.nodes[id];
    return n?.kind === "element" && n.tag === tag ? [n] : [];
  });

/**
 * The components that draw a control of their own, or may (a chip pressed, Markdown's links, a
 * frame's page): a row holding one is no listbox option. Each tag RemoteNodes.tsx draws is here or
 * in PLAIN_TAGS (test/itemListRows.test.ts), so a new one is placed on purpose; until then it
 * counts as a control, the safe side.
 */
export const CONTROL_TAGS: ReadonlySet<string> = new Set([
  "ui-button", "ui-icon-button", "ui-copy-button", "ui-split-button", "ui-link", "ui-chip", "ui-agent-chip",
  "ui-checkbox", "ui-switch", "ui-select", "ui-segmented", "ui-radio-group", "ui-listbox", "ui-picker", "ui-multi-picker",
  "ui-combobox", "ui-text-field", "ui-text-area", "ui-path-field", "ui-number-field", "ui-slider", "ui-range-slider",
  "ui-tag-input", "ui-kv-editor", "ui-date-field", "ui-time-field", "ui-icon-picker", "ui-file-dialog",
  "ui-menu", "ui-popover", "ui-dialog", "ui-confirm", "ui-form-dialog", "ui-disclosure", "ui-tabs", "ui-rail",
  "ui-breadcrumb", "ui-toolbar", "ui-page-toolbar", "ui-splitter", "ui-grid", "ui-grid-handle", "ui-scroll", "ui-table",
  "ui-list", "ui-tree", "ui-item-list", "ui-findings", "ui-commit-list", "ui-blame", "ui-conflict",
  "ui-code-editor", "ui-diff", "ui-log", "ui-terminal", "ui-markdown", "ui-code-block", "ui-pdf", "ui-video", "ui-graph",
  "ui-chart", "ui-legend", "ui-browser", "ui-frame", "ui-capture", "ui-slot",
]);

/** The components that draw no control themselves (their children are looked at all the same). */
export const PLAIN_TAGS: ReadonlySet<string> = new Set([
  "ui-stack", "ui-row", "ui-divider", "ui-text", "ui-heading", "ui-code", "ui-badge", "ui-spinner", "ui-svg", "ui-image",
  "ui-panel", "ui-kv", "ui-stat", "ui-card", "ui-file-icon", "ui-progress", "ui-meter", "ui-gauge", "ui-status-dot",
  "ui-status", "ui-time", "ui-empty", "ui-avatar", "ui-callout", "ui-page-header", "ui-tooltip",
]);

let registry: ReadonlySet<string> | null = null;
/**
 * Whether a node of `tag` draws a control: a control tag, or one the registry draws but neither list
 * places. A part its parent draws (a card's header, a kv item) is neither, and its children tell.
 */
function drawsControl(tag: string): boolean {
  if (CONTROL_TAGS.has(tag)) return true;
  if (PLAIN_TAGS.has(tag)) return false;
  registry ??= new Set(drawnTags());
  return registry.has(tag);
}

/** Whether the nodes `ids`, or any node under them, draw a control. */
function holdsControl(ctx: Ctx, ids: readonly string[]): boolean {
  const todo = [...ids];
  const seen = new Set<string>();
  for (let id = todo.pop(); id !== undefined; id = todo.pop()) {
    if (seen.has(id)) continue;
    seen.add(id);
    const n = ctx.rt.tree.nodes[id];
    if (n?.kind !== "element") continue;
    if (drawsControl(n.tag)) return true;
    todo.push(...n.children);
  }
  return false;
}

/** An item list's rows as a treegrid's, all at the top level. */
const FLAT_GRID = { level: () => 1, expanded: () => undefined };

export const Kv: Part = (props) => {
  const layout = () => (props.node.props.layout === "stacked" ? "stacked" : "inline");
  const label = () => textOf(props.node.props.label) || undefined;
  return (
    <LibKv layout={layout()} aria-label={label()} data-node={props.node.id}>
      <For each={elementsOf(props.ctx, props.node.children, "ui-kv-item")}>
        {(item) => (
          <LibKvItem label={textOf(item.props.label)} mono={flag(item.props.mono)} layout={layout()}>
            <RemoteChildren ids={item.children} ctx={props.ctx} />
          </LibKvItem>
        )}
      </For>
    </LibKv>
  );
};

export const Stat: Part = (props) => (
  <LibStat
    label={textOf(props.node.props.label)}
    value={textOf(props.node.props.value)}
    delta={textOf(props.node.props.delta) || undefined}
    trend={trendOf(props.node.props.trend)}
    deltaTone={toneOf(props.node.props.deltaTone)}
    hint={textOf(props.node.props.hint) || undefined}
    tone={toneOf(props.node.props.tone)}
  />
);

/** A card's children that are its head's, not its body. */
const CARD_HEAD = new Set(["ui-card-actions", "ui-card-header"]);

export const Card: Part = (props) => {
  const actions = () => elementsOf(props.ctx, props.node.children, "ui-card-actions");
  const header = () => elementsOf(props.ctx, props.node.children, "ui-card-header")[0];
  const body = () => props.node.children.filter((id) => {
    const n = props.ctx.rt.tree.nodes[id];
    return !(n?.kind === "element" && CARD_HEAD.has(n.tag));
  });
  const level = () => Math.min(6, Math.max(2, (Number(props.node.props.level) || 2) + props.ctx.headingOffset)) as 2 | 3 | 4 | 5 | 6;
  return (
    <div data-node={props.node.id} class="contents">
      <LibCard
        title={textOf(props.node.props.title) || undefined}
        subtitle={textOf(props.node.props.subtitle) || undefined}
        icon={textOf(props.node.props.icon) || undefined}
        label={textOf(props.node.props.label) || undefined}
        level={level()}
        header={<Show when={header()}>{(h) => <RemoteChildren ids={h().children} ctx={props.ctx} />}</Show>}
        actions={actions().length > 0 ? <For each={actions()}>{(a) => <RemoteChildren ids={a.children} ctx={props.ctx} />}</For> : undefined}
      >
        <RemoteChildren ids={body()} ctx={props.ctx} />
      </LibCard>
    </div>
  );
};

export const Findings: Part = (props) => {
  const groups = createMemo(() => findingGroupsOf(props.node.props.groups));
  return (
    <LibFindings
      label={textOf(props.node.props.label)}
      groups={groups()}
      empty={textOf(props.node.props.empty) || undefined}
      keep={keepOf(props.node)}
      onOpen={(key, group) => { props.ctx.rt.event(props.node.id, "open", { key, group }); }}
    />
  );
};

export const FileIcon: Part = (props) => <LibFileIcon path={textOf(props.node.props.path)} dir={flag(props.node.props.dir)} />;

/** A row of an item list as the list holds it: its node and the sort keys it declared. */
interface ItemRow {
  key: string;
  node: ElementNode;
}

const keysOf = (value: unknown): string[] => (Array.isArray(value) ? value.filter((k): k is string => typeof k === "string") : []);
const pageSizeOf = (value: unknown): number | undefined => (typeof value === "number" && Number.isInteger(value) && value >= 1 ? Math.min(value, 1000) : undefined);

export const ItemList: Part = (props) => {
  const id = () => props.node.id;
  const rt = () => props.ctx.rt;
  const rows = createMemo((): ItemRow[] => {
    const seen = new Set<string>();
    return elementsOf(props.ctx, props.node.children, "ui-list-item").flatMap((node) => {
      const key = textOf(node.props.key);
      if (key === "" || seen.has(key)) return [];
      seen.add(key);
      return [{ key, node }];
    });
  });
  const options = createMemo(() => itemSortOptionsOf(props.node.props.sortOptions));
  const sortOptions = createMemo((): SortOption<ItemRow>[] =>
    options().map((o) => ({
      id: o.id,
      label: o.label,
      compare: (a, b) => compareSortKeys(keyOf(a, o.id), keyOf(b, o.id)),
    })),
  );
  const keyOf = (row: ItemRow, option: string) => {
    const keys = row.node.props.sortKeys;
    return typeof keys === "object" && keys !== null && !Array.isArray(keys) ? sortKeyOf((keys as Record<string, unknown>)[option]) : undefined;
  };
  /** The view's `sort`, when it keeps one; else the list keeps its own. */
  const sort = (): SortState | null | undefined => {
    if (!("sort" in props.node.props)) return undefined;
    const s = itemSortOf(props.node.props.sort);
    return s === null ? null : { id: s.id, direction: s.dir === "asc" ? "ascending" : "descending" };
  };
  const changeSort = (next: SortState | null) => {
    const sent: ItemSort | null = next === null ? null : { id: next.id, dir: next.direction === "ascending" ? "asc" : "desc" };
    if ("sort" in props.node.props) rt().tree.local(id(), "sort", sent);
    rt().event(id(), "sort", { sort: sent });
  };
  const page = () => (typeof props.node.props.page === "number" ? props.node.props.page : undefined);
  const reorderable = () => flag(props.node.props.reorderable);
  const selected = () => (Array.isArray(props.node.props.selected) ? keysOf(props.node.props.selected) : undefined);
  // Rows holding a link or a button are a treegrid's rows: a listbox's option may hold no control.
  const controls = createMemo(() => rows().some((r) => holdsControl(props.ctx, r.node.children)));
  return (
    <div class={ITEM_LIST.frame} data-node={id()}>
      <Show when={rows().length > 0} fallback={<Show when={textOf(props.node.props.empty)}>{(e) => <p class={ITEM_LIST.empty}>{e()}</p>}</Show>}>
        <SelectList
          label={textOf(props.node.props.label)}
          keep={keepOf(props.node)}
          items={rows()}
          itemKey={(r) => r.key}
          multiple={flag(props.node.props.multiselect)}
          selected={selected()}
          onSelectionChange={(keys) => { rt().select(id(), keys, { key: keys.at(-1) ?? "" }); }}
          onActivate={(r) => { rt().event(id(), "activate", { key: r.key }); }}
          sortOptions={sortOptions()}
          sort={sort()}
          onSortChange={changeSort}
          pageSize={pageSizeOf(props.node.props.pageSize)}
          page={page()}
          onPageChange={(p) => { rt().event(id(), "page", { page: p }); }}
          onReorder={reorderable() ? (keys, to) => { rt().event(id(), "reorder", { keys, index: to.index, before: to.before }); } : undefined}
          treegrid={controls() ? FLAT_GRID : undefined}
        >
          {(r) => <ItemContent row={r.node} ctx={props.ctx} />}
        </SelectList>
      </Show>
    </div>
  );
};

/**
 * A row's content. With a `label`: the label's line (after the icon), the detail, then the row's
 * children. Without one the children are the row's name (a `ui-link`, a badge): they take the
 * first line, after the icon, and the detail comes under them.
 */
function ItemContent(props: { row: ElementNode; ctx: Ctx }) {
  const label = () => textOf(props.row.props.label);
  const detail = () => textOf(props.row.props.detail);
  const icon = () => textOf(props.row.props.icon);
  const extras = () => (
    <Show when={props.row.children.length > 0}>
      <div class={ITEM_LIST.extras}><RemoteChildren ids={props.row.children} ctx={props.ctx} /></div>
    </Show>
  );
  return (
    <div class={cx(ITEM_LIST.row, flag(props.row.props.dim) && ITEM_LIST.dim)}>
      <Show
        when={label() !== ""}
        fallback={
          <Show when={icon()} fallback={extras()}>
            {(name) => <div class={ITEM_LIST.lead}><Icon name={name()} />{extras()}</div>}
          </Show>
        }
      >
        <div class={ITEM_LIST.line}>
          <Show when={icon()}>{(name) => <Icon name={name()} />}</Show>
          <span class={ITEM_LIST.label}><MarkedText text={label()} marks={marksOf(props.row.props.marks, label())} /></span>
        </div>
      </Show>
      <Show when={detail()}>{(d) => <span class={ITEM_LIST.detail}>{d()}</span>}</Show>
      <Show when={label() !== ""}>{extras()}</Show>
    </div>
  );
}
