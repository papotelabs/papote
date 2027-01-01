// `ui-list` and `ui-tree`: a view's virtual list, drawn by the library's VirtualList (wiki: Remote
// rendering, "Virtual lists"). The view inserts `ui-list-item` children for the ranges the shell
// asks for; this bridge finds each by its `index`, sends `range`, `select` (with a seq: the shell
// shows the selection at once; `via` says whether a click, a key or a right-click made it), `activate`, `toggle`, `typeahead`, `key`, `focus`, `blur` and
// `contextmenu` and, for a `reorderable` `ui-list`, `reorder` (the view moves the row), and opens
// the list's `menu` place with the row's `menuContext`. Focus and the
// selection are written in the tree as the person moves them, so the view's props stay true.

import { createMemo } from "solid-js";
import { TONES, type Density, type RowRef, type ScrollTo, type Tone } from "@papote/plugin";
import { textOf } from "../../plugins/components";
import { factsOf } from "../../state/shellMenu";
import { matchKeys, modsOf, onMac } from "../../plugins/keys";
import type { ElementNode } from "../../plugins/tree";
import { VirtualList, type RowInfo } from "../lib/VirtualList";
import { countOf } from "../lib/virtual";
import { marksOf } from "../lib/marks";
import { useKept } from "../lib/useKept";
import { RemoteChildren } from "./RemoteNodes";
import { flag, keepOf, openNodeMenu, scopeOf, viewPoint, type Part } from "./remoteCtx";
import { WandHosted } from "./NodeWand";

/** A `menuContext` over this many bytes of JSON (UTF-8) is not passed on (the spec's 1 KB). */
const MAX_MENU_CONTEXT = 1024;

const densityOf = (value: unknown): Density => (value === "regular" ? "regular" : "compact");

function scrollToOf(value: unknown): ScrollTo | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const v = value as Record<string, unknown>;
  return typeof v.index === "number" && typeof v.seq === "number" ? { index: v.index, seq: v.seq, align: alignOf(v.align) } : undefined;
}

/** `start`, `center` or `nearest`; none for anything else. */
function alignOf(value: unknown): ScrollTo["align"] {
  return value === "start" || value === "center" || value === "nearest" ? value : undefined;
}

/** A row's tone of the contract, or none (a neutral tone keeps the row's own colour). */
function rowToneOf(value: unknown): Tone | undefined {
  return typeof value === "string" && (TONES as readonly string[]).includes(value) && value !== "neutral" ? (value as Tone) : undefined;
}

/** A row's `decoration`: a letter of 1–2 characters, its tone and tooltip; anything else is dropped. */
export function decorationOf(value: unknown): RowInfo["decoration"] {
  if (typeof value !== "object" || value === null) return undefined;
  const v = value as Record<string, unknown>;
  if (typeof v.letter !== "string") return undefined;
  const letter = Array.from(v.letter).slice(0, 2).join("");
  if (letter.trim() === "") return undefined;
  const title = typeof v.title === "string" && v.title !== "" ? v.title.slice(0, 200) : undefined;
  return { letter, tone: rowToneOf(v.tone) ?? "neutral", title };
}

/** A kept row key: a string of 1 to 1024 characters. */
const readRowKey = (value: unknown): string | undefined => (typeof value === "string" && value.length > 0 && value.length <= 1024 ? value : undefined);

const keysOf = (value: unknown): string[] => (Array.isArray(value) ? value.filter((k): k is string => typeof k === "string") : []);

/** A row's `menuContext`, copied (factsOf), when it is an object within the cap; else none. */
export function smallContext(value: unknown): Record<string, unknown> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  try {
    return new TextEncoder().encode(JSON.stringify(value)).length <= MAX_MENU_CONTEXT ? factsOf(value as Record<string, unknown>) : undefined;
  } catch {
    return undefined;
  }
}

export const List: Part = (props) => {
  const id = () => props.node.id;
  const nodes = () => props.ctx.rt.tree.nodes;
  const rt = () => props.ctx.rt;

  /** The held rows by index, and indexes by key: read again when the children change. */
  const held = createMemo(() => {
    const byIndex = new Map<number, string>();
    const byKey = new Map<string, number>();
    for (const child of props.node.children) {
      const n = nodes()[child];
      if (n?.kind !== "element" || n.tag !== "ui-list-item") continue;
      const index = n.props.index;
      const key = textOf(n.props.key);
      if (typeof index !== "number" || !Number.isInteger(index) || index < 0 || key === "") continue;
      byIndex.set(index, child);
      byKey.set(key, index);
    }
    return { byIndex, byKey, indexes: [...byIndex.keys()] };
  });

  const item = (index: number): ElementNode | undefined => {
    const child = held().byIndex.get(index);
    const n = child === undefined ? undefined : nodes()[child];
    return n?.kind === "element" ? n : undefined;
  };

  const row = (index: number): RowInfo | undefined => {
    const n = item(index);
    if (!n) return undefined;
    const depth = n.props.depth;
    const label = textOf(n.props.label);
    return {
      key: textOf(n.props.key),
      label,
      marks: marksOf(n.props.marks, label),
      depth: typeof depth === "number" && Number.isInteger(depth) ? Math.min(64, Math.max(0, depth)) : 0,
      expanded: flag(n.props.expandable) ? flag(n.props.expanded) : null,
      dim: flag(n.props.dim),
      icon: textOf(n.props.icon) || undefined,
      tone: rowToneOf(n.props.tone),
      decoration: decorationOf(n.props.decoration),
    };
  };

  let rangeSeq = 0;
  // Under the node's `keep`, the row the person last focused comes back focused when the list is
  // drawn again, unless the view names one; a key no row has any more is passed over by the list.
  const [keptFocus, setKeptFocus] = useKept(() => keepOf(props.node), "focusKey", "", readRowKey);

  const onMenu = (r: RowRef | null, at: { x: number; y: number }, via: "mouse" | "key", from: HTMLElement | null) => {
    const menuProps = { menu: props.node.props.menu, menuContext: r ? smallContext(item(r.index)?.props.menuContext) : undefined };
    if (r && openNodeMenu(props.ctx, menuProps, at, from)) return;
    const point = viewPoint(props.ctx, at.x, at.y);
    rt().event(id(), "contextmenu", { ...r, ...point, via });
  };

  const onKey = (e: KeyboardEvent, r: RowRef | null): boolean => {
    if (!rt().tree.listens(id(), "key")) return false;
    const name = matchKeys(props.node.props.keys, e, onMac());
    if (name === null) return false;
    rt().event(id(), "key", { name, mods: modsOf(e), ...r });
    return true;
  };

  return (
    <div
      class="ui-list flex min-block-0 flex-1 flex-col"
      data-node={props.node.id}
      data-key-scope={scopeOf(props.ctx, props.node.props.scope)}
      ref={(el) => { props.ctx.setEl(props.node.id, el); }}
      onFocusIn={(e) => { if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) rt().event(id(), "focus", {}); }}
      onFocusOut={(e) => { if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) rt().event(id(), "blur", {}); }}
    >
      <VirtualList
        label={textOf(props.node.props.label)}
        tree={props.node.tag === "ui-tree"}
        count={countOf(props.node.props.count)}
        density={densityOf(props.node.props.density)}
        multiselect={flag(props.node.props.multiselect)}
        typeahead={flag(props.node.props.typeahead)}
        selected={keysOf(props.node.props.selected)}
        focusKey={textOf(props.node.props.focusKey) || keptFocus() || undefined}
        scrollTo={scrollToOf(props.node.props.scrollTo)}
        keep={keepOf(props.node)}
        domId={`${props.ctx.domId}-${props.node.id}`}
        row={row}
        indexOfKey={(key) => held().byKey.get(key)}
        held={() => held().indexes}
        content={(index) => {
          const n = item(index);
          return n ? (
            <WandHosted ctx={props.ctx} menu={props.node.props.menu} menuContext={smallContext(n.props.menuContext)} inRow>
              <RemoteChildren ids={n.children} ctx={props.ctx} />
            </WandHosted>
          ) : null;
        }}
        onRange={(from, to) => { rangeSeq += 1; rt().event(id(), "range", { from, to, seq: rangeSeq }); }}
        onSelect={(selected, r, mods, anchor, via) => { rt().select(id(), selected, { ...r, via, mods, ...(anchor === undefined ? {} : { anchor }) }); }}
        onFocusKey={(key) => {
          if (key === "") return;
          rt().tree.local(id(), "focusKey", key);
          setKeptFocus(key);
        }}
        onActivate={(r) => { rt().event(id(), "activate", r); }}
        onToggle={(r, expanded) => { rt().event(id(), "toggle", { ...r, expanded }); }}
        onMenu={onMenu}
        onKey={onKey}
        onTypeaheadMiss={(text, from) => { rt().event(id(), "typeahead", { text, from }); }}
        onReorder={props.node.tag === "ui-list" && flag(props.node.props.reorderable)
          ? (r, to) => { rt().event(id(), "reorder", { key: r.key, from: r.index, to }); }
          : undefined}
      />
    </div>
  );
};
