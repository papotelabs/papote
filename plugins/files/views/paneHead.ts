// The file pane's header (filePane.ts): a `ui-page-header` with the path, cut in its middle, and its
// mark (Unsaved, Read-only), then a toolbar whose controls are Copy path, Save and the switch
// (Text | Rendered for Markdown, Code | Preview for an SVG) and whose action is Refresh. Its props
// are set in place, each sent only when it changes; Copy path, Save and the switch stay while
// theirs are shown, so the focus on them does. The box around it is the `files.editor` place
// (headMenu.ts), whose wand the shell draws after the controls. The pane keeps the state; this draws it.

import { LiveProp, Region, el, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { HeadMenu } from "./headMenu.ts";
import { isMode, type Mode } from "./mode.ts";
import { markOf, modeLabel, modeOptions } from "./paneNodes.ts";
import { SaveButton } from "./saveButton.ts";
import { isSent, sentTitle } from "./sent.ts";
import type { Strings } from "./strings.ts";

/** What the header shows of the file. */
export interface HeadState {
  path: string | null;
  readOnly: boolean;
  dirty: boolean;
  /** Save is shown: the file is edited in the editor. */
  editing: boolean;
  /** Save is shown too: the file is drawn as last saved (Rendered, an SVG's Preview) and has unsaved edits. */
  asSaved?: boolean;
  /** Soft line wrapping is on in the editor. */
  wrap: boolean;
  /** Why the file is read-only, under its path (the header's meta line); none while it is not, or no reason is known. */
  why?: string | null;
}

/** What the header's controls do. */
export interface HeadActions {
  save(): void;
  refresh(): void;
  mode(mode: Mode): void;
  /** Wrap lines was pressed. */
  wrap(): void;
}

export class PaneHead {
  private readonly saveButton = new SaveButton();
  private readonly switchBox = new Region({ gap: 2 });
  /** Copy path, while a file is shown. */
  private readonly copyBox = new Region({ gap: 0 });
  private readonly header: ElementNode<"ui-page-header">;
  private readonly toolbar: ElementNode<"ui-page-toolbar">;
  private readonly live: {
    title: LiveProp<"ui-page-header", "title">;
    badge: LiveProp<"ui-page-header", "badge">;
    meta: LiveProp<"ui-page-header", "meta">;
    label: LiveProp<"ui-page-toolbar", "label">;
    overflow: LiveProp<"ui-page-toolbar", "overflowLabel">;
    items: LiveProp<"ui-page-toolbar", "items">;
  };
  private readonly headMenu: HeadMenu;
  /** Whether the row after Save, or after the switch, is the wand's slot: one of the two. */
  private readonly wandAt: { save: LiveProp<"ui-row", "wandSlot">; switch: LiveProp<"ui-row", "wandSlot"> };
  /** The switch, while one is shown. */
  private switcher: ElementNode<"ui-segmented"> | null = null;
  private readonly actions: HeadActions;

  constructor(s: Strings, actions: HeadActions) {
    this.actions = actions;
    // Save and the switch are controls, not items: their nodes stay while their file is shown, so the focus on them does.
    // Save and the switch each sit in a row that never wraps, with a place for the wand after them; one of the two is the
    // wand's slot, the switch's while one is shown, else Save's (switchRecords). The shell draws there the wand of the
    // place the box around the header names (headMenu.ts), and nothing while it names none. In a narrow pane the controls
    // wrap, and the wand then goes with the switch or Save rather than alone on a row. No node moves, so Save keeps the focus.
    const bySave = el("ui-row", { gap: 0, wandSlot: true });
    const bySwitch = el("ui-row", { gap: 0, wandSlot: false });
    this.wandAt = { save: new LiveProp(bySave, "wandSlot"), switch: new LiveProp(bySwitch, "wandSlot") };
    const controls = [
      this.copyBox.node,
      el("ui-row", { gap: 2, align: "center" }, [this.saveButton.box.node, bySave]),
      el("ui-row", { gap: 2, align: "center" }, [this.switchBox.node, bySwitch]),
    ];
    this.toolbar = el("ui-page-toolbar", { label: s.t("fileActions"), overflowLabel: s.t("moreActions"), items: [] }, controls, {
      press: ({ key }) => {
        if (key === "refresh") actions.refresh();
        else if (key === "wrap") actions.wrap();
      },
    });
    this.header = el("ui-page-header", { title: s.t("noFile"), truncate: "middle" }, [this.toolbar]);
    this.live = {
      title: new LiveProp(this.header, "title"),
      badge: new LiveProp(this.header, "badge"),
      meta: new LiveProp(this.header, "meta"),
      label: new LiveProp(this.toolbar, "label"),
      overflow: new LiveProp(this.toolbar, "overflowLabel"),
      items: new LiveProp(this.toolbar, "items"),
    };
    this.headMenu = new HeadMenu(el("ui-stack", { gap: 0 }, [this.header]));
  }

  /** The header's node, placed by the pane. */
  get row(): ElementNode<"ui-stack"> {
    return this.headMenu.row;
  }

  /** The path and its mark, Copy path, Save, Refresh; never the switch. `rebuild`: for new words. */
  records(state: HeadState, s: Strings, rebuild = false): MutationRecord[] {
    const { path } = state;
    // A text a reply was sent (sent.ts): its title for a path, always read-only, and no path to copy,
    // file to read again or place of a file's menu.
    const sent = path !== null && isSent(path);
    const file = sent ? null : path;
    const show = file !== null && (state.editing || state.asSaved === true) && !state.readOnly;
    const save = this.saveButton.records(show, path === null || !state.dirty, s.t("save"), () => this.actions.save(), rebuild);
    const copy = this.copyBox.show([file, s], () =>
      file === null ? null : el("ui-copy-button", { text: file, copyLabel: s.t("copyPath"), copiedLabel: s.t("pathCopied"), size: "small" }),
    );
    // Wrap lines only while a file is in the text editor (not an image, a PDF, Rendered, or a sent text).
    const wrap: ToolbarItem[] = file !== null && state.editing ? [{ key: "wrap", label: s.t("wrapLines"), icon: "wrap-text", iconOnly: true, pressed: state.wrap }] : [];
    const items: ToolbarItem[] = file === null ? [] : [...wrap, { key: "refresh", label: s.t("refreshFile"), icon: "refresh-cw", iconOnly: true }];
    const title = path === null ? s.t("noFile") : sent ? sentTitle(path, s) : path;
    return [
      ...this.headMenu.update(file),
      ...this.live.title.set(title),
      ...this.live.badge.set(path === null ? null : markOf(s, state.readOnly || sent, state.dirty)),
      ...this.live.meta.set(file !== null && state.readOnly ? (state.why ?? null) : null),
      ...this.live.label.set(s.t("fileActions")),
      ...this.live.overflow.set(s.t("moreActions")),
      ...this.live.items.set(items),
      ...copy,
      ...save,
    ];
  }

  /** A new switch showing `mode` (null: none), of an SVG when `svg`; the wand goes beside it, else beside Save. */
  switchRecords(mode: Mode | null, svg: boolean, s: Strings): MutationRecord[] {
    this.switcher = null;
    if (mode !== null) {
      this.switcher = el("ui-segmented", { value: mode, label: modeLabel(s, svg), options: modeOptions(s, svg) }, [], {
        change: ({ value }) => {
          if (isMode(value)) this.actions.mode(value);
        },
      });
    }
    const switched = mode !== null;
    const wand = [...this.wandAt.switch.set(switched), ...this.wandAt.save.set(!switched)];
    return [...this.switchBox.fill(this.switcher), ...wand];
  }

  /** The switch shown, set to `mode` in place. */
  switchValue(mode: Mode): MutationRecord[] {
    return this.switcher ? [setProp(this.switcher, "value", mode)] : [];
  }

  /** The switch shown, in new words. */
  relabelSwitch(svg: boolean, s: Strings): MutationRecord[] {
    return this.switcher ? [setProp(this.switcher, "label", modeLabel(s, svg)), setProp(this.switcher, "options", modeOptions(s, svg))] : [];
  }
}
