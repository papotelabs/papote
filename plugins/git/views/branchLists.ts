// The branch selector's lists, drawn (branchSections.ts says what they hold): the top list of
// favourites and recent rows, then a `ui-disclosure` per section, or the filter's flat list. The
// nodes are kept while the same parts show and only their props change, so a star pressed or a
// list read again leaves the focus where it was; they are built again when a part comes or goes.
// The sections unfolded are kept (kept.ts `branch.unfolded`).

import { el, refill, send, setProp, setText, text, type ChoiceOption, type ElementNode, type ListboxGroup, type MutationRecord, type WireText } from "@papote/plugin/view";
import type { Lists, Section, SectionKey } from "./branchSections.ts";
import { kept } from "./kept.ts";

/** What a row's choice and its star do. */
export interface ListsActions {
  choose(value: string): void;
  star(value: string, on: boolean): void;
}

type Listbox = ElementNode<"ui-listbox">;

/** One part as it is drawn now. */
type Part =
  | { kind: "picks"; node: Listbox }
  | { kind: "flat"; node: Listbox }
  | { kind: "note"; node: ElementNode<"ui-text">; text: WireText }
  | { kind: SectionKey; node: ElementNode<"ui-disclosure">; list: Listbox };

export class ListsDrawer {
  readonly box: ElementNode<"ui-stack"> = el("ui-stack", { gap: 1 });
  private parts: Part[] = [];

  private readonly actions: ListsActions;

  constructor(actions: ListsActions) {
    this.actions = actions;
  }

  /** Draws `lists` (null: nothing, the dropdown closed or no list read). */
  draw(lists: Lists | null): void {
    const shape = shapeOf(lists);
    if (lists === null || shape.join() !== this.parts.map((p) => p.kind).join()) {
      const parts = lists === null ? [] : this.build(lists);
      send(...refill(this.box, this.parts.length, parts.map((p) => p.node)));
      this.parts = parts;
      return;
    }
    send(...this.parts.flatMap((p) => this.update(lists, p)));
  }

  /** A list of rows; `locked`: drawn disabled, none can be chosen (a conversation's worktree is looked at). */
  private listbox(label: string, lists: Lists, value: string, options: ChoiceOption[], groups: ListboxGroup[]): Listbox {
    return el("ui-listbox", { label, value, mono: true, check: "start", disabled: lists.locked, groups, options }, [], {
      change: ({ value: v }) => { this.actions.choose(v); },
      toggle: ({ value: v, pressed }) => { this.actions.star(v, pressed); },
    });
  }

  private build(lists: Lists): Part[] {
    const out: Part[] = [];
    if (lists.empty !== null) {
      const note = text(lists.empty);
      out.push({ kind: "note", node: el("ui-text", { size: "small", emphasis: "low" }, [note]), text: note });
    }
    if (lists.kind === "flat") {
      if (lists.options.length > 0) out.push({ kind: "flat", node: this.listbox(lists.label, lists, lists.value, lists.options, lists.groups) });
      return out;
    }
    if (lists.picks.length > 0) out.unshift({ kind: "picks", node: this.listbox(lists.label, lists, lists.value, lists.picks, lists.groups) });
    for (const s of lists.sections) {
      const list = this.listbox(s.listLabel, lists, s.value, s.options, []);
      const node = el("ui-disclosure", { label: s.label, detail: s.detail, open: kept().branchUnfolded.get().includes(s.key) }, [list], {
        toggle: ({ open }) => { unfold(s.key, open); },
      });
      out.push({ kind: s.key, node, list });
    }
    return out;
  }

  private update(lists: Lists, part: Part): MutationRecord[] {
    if (part.kind === "note") return [setText(part.text, lists.empty ?? "")];
    if (part.kind === "picks" || part.kind === "flat") {
      return [
        setProp(part.node, "label", lists.label),
        setProp(part.node, "options", lists.kind === "flat" ? lists.options : lists.picks),
        setProp(part.node, "groups", lists.groups),
        setProp(part.node, "value", lists.value),
        setProp(part.node, "disabled", lists.locked),
      ];
    }
    const s: Section | undefined = lists.kind === "sections" ? lists.sections.find((x) => x.key === part.kind) : undefined;
    if (!s) return [];
    return [
      setProp(part.node, "label", s.label),
      setProp(part.node, "detail", s.detail),
      setProp(part.list, "label", s.listLabel),
      setProp(part.list, "options", s.options),
      setProp(part.list, "value", s.value),
      setProp(part.list, "disabled", lists.locked),
    ];
  }
}

/** Keeps `key` unfolded (`open`) or folded, for every view of the plugin (kept.ts). */
function unfold(key: SectionKey, open: boolean): void {
  const now = kept().branchUnfolded.get().filter((k) => k !== key);
  kept().branchUnfolded.set(open ? [...now, key] : now);
}

/** The parts `lists` shows, in order. */
function shapeOf(lists: Lists | null): string[] {
  if (lists === null) return [];
  const note = lists.empty === null ? [] : ["note"];
  if (lists.kind === "flat") return [...note, ...(lists.options.length > 0 ? ["flat"] : [])];
  return [...(lists.picks.length > 0 ? ["picks"] : []), ...note, ...lists.sections.map((s) => s.key)];
}
