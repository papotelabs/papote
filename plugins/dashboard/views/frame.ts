// One panel's frame (wiki: Dashboard plugin › Frame, › Panel states, › How a panel is drawn): a
// `ui-grid-cell` holding a `ui-panel` (banded when another plugin lends it, dashed when that panel
// is missing) with the head (one line: the title as the cell's `ui-grid-handle`, the lending plugin,
// a Note's own buttons, the ⋯ of its menu), a divider, and the body: the Note, the Todos, a conversation panel
// (views/convBody.ts), the lent view in a
// `ui-slot`, or the words of its state. A fixed-height panel scrolls its body in a `ui-scroll`.
//
// A frame is kept while its shape holds (its state) and updated in place: a new place or size is a
// prop of its cell, and a lent view gets its new `context` without restarting. A panel going from
// fitting its content to a fixed height (or back) keeps its cell and head, so the keyboard's focus
// on its title or grip holds; only its body is built again, in or out of its scroll box.

import { OWNED_SLOT_CONTEXT_MAX_BYTES, command, el, insert, remove, setProp, setText, text, workspaceLink, type ElementNode, type MutationRecord, type WireText } from "@papote/plugin/view";
import { ConvBody } from "./convBody.ts";
import type { Data } from "./data.ts";
import { notLoaded } from "./failures.ts";
import type { Local } from "./local.ts";
import { pluginName, removeOnly, type PanelState } from "./model.ts";
import { NoteBody } from "./note.ts";
import type { Key, Words } from "./strings.ts";
import { TodosBody } from "./todos.ts";
import type { PanelData } from "../shared/types.ts";
import type { Placed } from "../shared/layout.ts";

/** What a frame needs of the page. */
export interface PanelHost {
  readonly w: Words;
  readonly data: Data;
  /** What this computer knows of the automated notes: their states and last outputs. */
  readonly local: Local;
  /** Reads the file again and draws it (an automation changed since it was shown). */
  reload(): void;
  /** Asks again which plugins lend panels, for the person (Retry). */
  relist(): void;
  readonly dashboardId: () => string;
  /** Opens the menu of `panel`: by its ⋯ (`anchor`) or at a point (a right click). */
  openMenu(panel: PanelData, where: { anchor: string } | { at: { x: number; y: number } }): void;
  /**
   * Saves the panel's config (and title); answers why not, or that it is saved, with its automation's
   * hash if it has one. A refusal is told by the page in a toast, the backend's words after those of
   * `what` (the layout's when left out); `null`: not told, the caller answers who asked (a lent panel).
   */
  savePanel(id: string, change: { config: Record<string, unknown>; title?: string }, what?: Key | null): Promise<Saved>;
  /** One todo operation; answers whether it was done (why not is told by the page in a toast). */
  todo(op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>): Promise<boolean>;
}

/** How a panel's save ended: why not, or saved, with the approval hash of the automation it saved (the one to approve). */
export type Saved = { ok: false; why: string } | { ok: true; hash: string | undefined };

/** A frame's shape: what makes it built again rather than updated. */
export function shapeOf(state: PanelState): string {
  return JSON.stringify(state);
}

/**
 * Whether the frame holds a panel of another plugin (`other`), drawn lent (banded) or missing
 * (dashed, without the band: the mockup's `.db-frame.gone`).
 */
function marks(state: PanelState): { other: boolean; lent: boolean; missing: boolean } {
  const other = state.kind !== "note" && state.kind !== "todos" && state.kind !== "conversations";
  const missing = removeOnly(state);
  return { other, lent: other && !missing, missing };
}

/**
 * Which of the panels named alike a panel is, in reading order (`n` of `count`, with `count` at
 * least 2): their regions would else bear one name (axe `landmark-unique`). Grid.ts counts them.
 */
export interface Twin {
  n: number;
  count: number;
}

/** What a frame holds. `dispose`: the frame was dropped; an answer that comes later must touch nothing. */
type Body = { node: ElementNode; update(panel: PanelData): MutationRecord[]; dispose?(): void };

/** The state words of a panel that is not drawn, with their mark (wiki: › Panel states). */
const STATE_MARKS = {
  "not-added": { icon: "plug", word: "stateNotAdded" },
  "not-offered": { icon: "x", word: "stateNotOffered" },
  broken: { icon: "x", word: "stateNotOffered" },
  "switched-off": { icon: "eye", word: "stateSwitchedOff" },
  failed: { icon: "triangle-alert", word: "stateFailed" },
} as const;

export class Frame {
  readonly cell: ElementNode<"ui-grid-cell">;
  readonly shape: string;
  private readonly title: WireText;
  /** The nodes the title names: the ⋯ of the panel's menu, the scroll box (a Note names its own buttons). */
  private readonly named: { menu: ElementNode<"ui-icon-button">; scroll: ElementNode<"ui-scroll"> | null };
  /** The head: the title, the lending plugin's chip while shown (`chip`), then the buttons. */
  private readonly head: ElementNode<"ui-row">;
  private chip = false;
  /** The head's buttons: a Note's own (its `head`), then the ⋯. */
  private readonly actions: ElementNode<"ui-row">;
  private body: Body;
  private readonly state: PanelState;
  /** The frame: the head, a divider, then the body (in its scroll box when the height is fixed). */
  private readonly frame: ElementNode<"ui-panel">;
  private placed: Placed<PanelData>;
  /** Which of the panels named alike this one is; `null` when no other is. */
  private twin: Twin | null;

  private readonly host: PanelHost;

  constructor(
    host: PanelHost,
    placed: Placed<PanelData>,
    state: PanelState,
    /** A Note just added opens on its text. */
    open = false,
    twin: Twin | null = null,
  ) {
    this.host = host;
    const w = host.w;
    this.placed = placed;
    this.twin = twin;
    this.state = state;
    this.shape = shapeOf(state);
    this.title = text(placed.title);
    const menu: ElementNode<"ui-icon-button"> = el("ui-icon-button", { icon: "ellipsis", label: w.t("panelActions", { title: placed.title }), size: "small" }, [], {
      press: () => host.openMenu(this.placed, { anchor: menu.id }),
    });
    this.named = { menu, scroll: null };
    this.body = this.bodyFor(placed, open);
    this.actions = el("ui-row", { gap: 1, align: "center", justify: "end" }, [...(this.body instanceof NoteBody ? [this.body.head] : []), menu]);
    const { lent, missing } = marks(state);
    // One line at every width, never wrapping: the title is cut, the chip and the buttons keep their width.
    this.chip = this.wantsChip();
    this.head = el(
      "ui-row",
      { gap: 2, justify: "between", align: "center", padInline: 3, padBlock: 1 },
      [el("ui-heading", { level: 3, size: "small" }, [el("ui-grid-handle", {}, [this.title])]), ...(this.chip ? [this.badge()] : []), this.actions],
      { contextmenu: (p) => host.openMenu(this.placed, { at: { x: p.x, y: p.y } }) },
    );
    this.frame = el("ui-panel", { label: this.frameLabel(placed.title), ...(lent ? { lent } : {}), ...(missing ? { missing } : {}) }, [this.head, el("ui-divider"), this.content(placed)]);
    this.cell = el("ui-grid-cell", this.cellProps(placed), [this.frame]);
  }

  /** The lending plugin's name, when the panel is another plugin's; `null` for the Dashboard's own. */
  get from(): string | null {
    return marks(this.state).other ? this.pluginName() : null;
  }

  /** Opens a hand-written Note's form to have an agent write it; `null` when that is not offered. */
  get automate(): (() => void) | null {
    const body = this.body;
    return body instanceof NoteBody && body.canAutomate() ? () => body.automate() : null;
  }

  /**
   * Whether the lending plugin's chip stands between the title and the buttons: not in a panel one
   * column wide, nor when it would repeat the title (the frame's label and the menu's heading
   * still name the plugin).
   */
  private wantsChip(): boolean {
    const name = this.from;
    return name !== null && this.placed.width > 1 && name.toLowerCase() !== this.placed.title.trim().toLowerCase();
  }

  private badge(): ElementNode {
    return el("ui-badge", { icon: "puzzle" }, [this.host.w.t("lentBy", { plugin: this.pluginName() })]);
  }

  /** The body as drawn, padded: in a scroll box, named after the panel, when its height is fixed. */
  private content(p: PanelData): ElementNode {
    const padded = el("ui-stack", { pad: 3 }, [this.body.node], { contextmenu: (e) => this.host.openMenu(this.placed, { at: { x: e.x, y: e.y } }) });
    // Its scroll is kept by the shell, by panel (`keep`).
    this.named.scroll = p.height === "fit" ? null : el("ui-scroll", { label: this.host.w.t("scrollable", { title: p.title }), keep: `scroll:${p.id}` }, [padded]);
    return this.named.scroll ?? padded;
  }

  /** The lending plugin's display name. */
  private pluginName(): string {
    return "name" in this.state ? this.state.name : pluginName(this.host.data.list, this.placed.plugin);
  }

  /** The frame's name as a region: its title (and which of the panels named alike it is), and the plugin a lent panel comes from. */
  private frameLabel(title: string): string {
    const { other, missing } = marks(this.state);
    const w = this.host.w;
    const named = this.twin === null ? title : w.t("frameTwin", { title, n: this.twin.n, count: this.twin.count });
    if (!other) return named;
    return w.t(missing ? "frameFrom" : "frameLent", { title: named, plugin: this.pluginName() });
  }

  /** The records that name the frame as panel `twin.n` of those named alike, or alone (`null`). */
  retwin(twin: Twin | null): MutationRecord[] {
    if (twin?.n === this.twin?.n && twin?.count === this.twin?.count) return [];
    this.twin = twin;
    return [setProp(this.frame, "label", this.frameLabel(this.placed.title))];
  }

  private cellProps(p: Placed<PanelData>) {
    return { column: p.column, row: p.row, columns: p.width, rows: p.height, key: p.id, label: p.title };
  }

  private bodyFor(p: PanelData, open: boolean): Body {
    const w = this.host.w;
    const state = this.state;
    switch (state.kind) {
      case "note":
        return new NoteBody(this.host, p, open);
      case "todos":
        return new TodosBody(this.host, p);
      case "conversations":
        return new ConvBody(this.host, p, state.panel);
      case "lent":
        return new LentBody(this.host, p);
      case "loading": {
        const reading = w.t("loadingPanel", { title: p.title });
        return still(el("ui-empty", { title: reading }, [el("ui-spinner", { label: reading })]));
      }
      case "list-failed":
        // Why the lent panels could not be asked is the page's toast: here, what is missing.
        return still(notLoaded(w, "missingPanel", () => this.host.relist()));
      case "failed":
        return this.stateBody(w.t("pluginFailed", { plugin: state.name, message: state.message }));
      case "not-added":
        return this.stateBody(w.t("notAdded", { plugin: state.name }), el("ui-link", { href: workspaceLink(["settings", "marketplace", p.plugin]) }, [w.t("addIt")]));
      case "switched-off":
        return this.stateBody(w.t("switchedOff", { plugin: state.name }), el("ui-link", { href: workspaceLink(["settings", "plugins", p.plugin]) }, [w.t("pluginSettings")]));
      case "broken":
        return this.stateBody(w.t("broken", { plugin: state.name, message: state.message }));
      case "not-offered":
        return this.stateBody(w.t("notOffered", { plugin: state.name }));
    }
  }

  /** A state written in words and a mark, never by colour alone; `action` the way out, if any. */
  private stateBody(sentence: string, action?: ElementNode): Body {
    const mark = STATE_MARKS[this.state.kind as keyof typeof STATE_MARKS];
    return still(el("ui-empty", { title: this.host.w.t(mark.word), text: sentence, icon: mark.icon }, action ? [action] : []));
  }

  /** The records that show `placed` in this frame. */
  update(placed: Placed<PanelData>): MutationRecord[] {
    const before = this.placed;
    this.placed = placed;
    const out: MutationRecord[] = [];
    const now = this.cellProps(placed);
    const was = this.cellProps(before);
    for (const k of ["column", "row", "columns", "rows", "label"] as const) {
      if (now[k] !== was[k]) out.push(setProp(this.cell, k, now[k]));
    }
    if (placed.title !== before.title) {
      const w = this.host.w;
      const title = placed.title;
      out.push(setText(this.title, title), setProp(this.named.menu, "label", w.t("panelActions", { title })), setProp(this.frame, "label", this.frameLabel(title)));
      if (this.named.scroll) out.push(setProp(this.named.scroll, "label", w.t("scrollable", { title })));
    }
    if (this.wantsChip() !== this.chip) {
      this.chip = !this.chip;
      out.push(this.chip ? insert(this.head, 1, this.badge()) : remove(this.head, 1));
    }
    if ((placed.height === "fit") !== (before.height === "fit")) {
      const note = this.body instanceof NoteBody;
      this.body.dispose?.();
      this.body = this.bodyFor(placed, false);
      out.push(remove(this.frame, 2), insert(this.frame, 2, this.content(placed)));
      // A Note built again opens on the editor it had open (its draft is kept): its buttons are built again with it.
      if (note && this.body instanceof NoteBody) out.push(remove(this.actions, 0), insert(this.actions, 0, this.body.head));
      return out;
    }
    out.push(...this.body.update(placed));
    return out;
  }

  /** The grid dropped this frame. */
  dispose(): void {
    this.body.dispose?.();
  }
}

function still(node: ElementNode): Body {
  return { node, update: () => [] };
}

/** A lent panel's `context` as the shell weighs it: its JSON text in UTF-8. */
export function contextBytes(context: unknown): number {
  return new TextEncoder().encode(JSON.stringify(context)).length;
}

/** A lent panel: the contributor's view in its own worker, its settings written back through `config`. */
class LentBody implements Body {
  readonly node: ElementNode<"ui-slot">;
  private context: string;
  private readonly host: PanelHost;
  private panel: PanelData;
  private gone = false;

  dispose(): void {
    this.gone = true;
  }

  constructor(host: PanelHost, panel: PanelData) {
    this.host = host;
    this.panel = panel;
    this.context = JSON.stringify(this.contextOf(panel));
    // The panel's title is an h3: 2 more puts the lent view's level 2 (its headings, the titles of
    // its `ui-empty`) at h4, under it.
    this.node = el("ui-slot", { slot: "dashboard.panel", contribution: `${panel.plugin}.${panel.panel}`, context: this.contextOf(panel), fallback: host.w.t("slotFallback"), headingOffset: 2 }, [], {
      config: (p) => void this.save(p.request, p.config),
    });
  }

  private contextOf(p: PanelData) {
    return { instance: p.id, dashboard: this.host.dashboardId(), columns: p.width, rows: String(p.height), config: p.config };
  }

  update(panel: PanelData): MutationRecord[] {
    this.panel = panel;
    const next = this.contextOf(panel);
    const json = JSON.stringify(next);
    if (json === this.context) return [];
    this.context = json;
    return [setProp(this.node, "context", next)];
  }

  /**
   * The panel asked to save its settings: checked against the plugin's limit and against what the
   * shell lets a lent panel's `context` weigh (the config with the other fields), saved, answered.
   * A refusal goes to the panel that asked, which tells it: the Dashboard adds no toast of its own.
   */
  private async save(request: string, config: unknown): Promise<void> {
    if (typeof config !== "object" || config === null || Array.isArray(config)) {
      command(this.node, "config-result", { request, error: this.host.w.t("configNotObject") });
      return;
    }
    const next = config as Record<string, unknown>;
    const bytes = contextBytes({ ...this.contextOf(this.panel), config: next });
    const saved: Saved =
      bytes > OWNED_SLOT_CONTEXT_MAX_BYTES
        ? { ok: false, why: this.host.w.t("contextTooLarge", { size: this.host.w.bytes(bytes), max: this.host.w.bytes(OWNED_SLOT_CONTEXT_MAX_BYTES) }) }
        : await this.host.savePanel(this.panel.id, { config: next }, null);
    const why = saved.ok ? null : saved.why;
    if (this.gone) return;
    command(this.node, "config-result", why === null ? { request } : { request, error: why });
  }
}
