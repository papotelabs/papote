// One file's diff in the Git tab (gitTab.ts): its controls (which of the file's changes, Unified |
// Split, the whitespace option), what stands in place of a diff not drawn (a submodule, a binary
// file, no change under the whitespace option, a diff too large with Load the diff), and the
// `ui-diff`. Unified | Split and the whitespace option are kept for the whole plugin (kept.ts
// `tab.diff`), a diff too large loaded anyway per folder and file (`diff.loaded`); which change is
// shown is the address's (`?side=`), so a pick moves it and the Changes pane marks that row.

import { el, navigate, send, setProp, type DiffEvents, type ElementNode, type ViewSize } from "@papote/plugin/view";
import type { DiffSideName, FileDiff } from "../shared/types.ts";
import type { Outcome } from "./data.ts";
import { diffControls } from "./diffControls.ts";
import { notLoaded } from "./failures.ts";
import { diffLoadedId, keepName, kept, type DiffPick } from "./kept.ts";
import { defaultLayout, diffHref, diffSides, editorHref, isWhitespace, viewHref, type Place, type WhitespaceName } from "./model.ts";
import type { Words } from "./strings.ts";

/** What the diff needs from the tab. */
export interface TabDiffHost {
  words(): Words;
  size(): ViewSize;
  place(): Place;
  /** The file read, null while it is read. */
  file(): Outcome<FileDiff> | null;
  /** Reads the file again, under the whitespace option chosen. */
  reread(): void;
  redraw(): void;
  /** Reads everything again (Retry). */
  reload(): void;
  /** The diff's Find references answered. */
  references(found: DiffEvents["references"]): void;
}

export class TabDiff {
  private readonly host: TabDiffHost;
  private node: ElementNode<"ui-diff"> | null = null;

  constructor(host: TabDiffHost) {
    this.host = host;
  }

  /** The whitespace option the person chose, asked of the backend; null: the setting. */
  get whitespace(): WhitespaceName | null {
    return kept().tabDiff.get().whitespace;
  }

  /** The layout the person chose; null: the view's width decides. */
  private get layout() {
    return kept().tabDiff.get().layout;
  }

  private pick(patch: Partial<DiffPick>): void {
    kept().tabDiff.set({ ...kept().tabDiff.get(), ...patch });
  }

  /** The page is drawn again: the diff drawn before is gone. */
  forget(): void {
    this.node = null;
  }

  /** The view's width changed: the diff follows it until the person picks a layout. */
  resized(): void {
    if (this.layout === null && this.node) send(setProp(this.node, "layout", defaultLayout(this.host.size())));
  }

  /** Which of the file's changes, Unified | Split, and the whitespace option. */
  controls(sides: DiffSideName[], side: DiffSideName): ElementNode[] {
    const file = this.host.file();
    return diffControls(this.host.words(), {
      sides,
      side,
      layout: this.layout ?? defaultLayout(this.host.size()),
      whitespace: this.whitespace ?? (file?.ok ? file.value.whitespace : "all"),
      // What is shown is the address's: the tab reads the other change when it comes back.
      setSide: (picked) => {
        const place = this.host.place();
        navigate({ route: place.view === "diff" ? viewHref(place.path, picked, "diff") : diffHref(place.path, picked) });
      },
      setLayout: (layout) => {
        this.pick({ layout });
        if (this.node) send(setProp(this.node, "layout", layout));
      },
      setWhitespace: (option) => {
        this.pick({ whitespace: option });
        this.host.reread();
      },
    });
  }

  /** The diff of the file read, or what stands in its place. */
  body(): ElementNode[] {
    const w = this.host.words();
    const path = this.host.place().path;
    const file = this.host.file();
    if (file === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (!file.ok) return [notLoaded(w, "missing.diff", () => this.host.reload())];
    const f = file.value;
    const option = w.t(`ws.${isWhitespace(f.whitespace) ? f.whitespace : "all"}`);
    if (f.submodule) return [el("ui-text", { emphasis: "low" }, [w.t("submoduleFile", { path })])];
    if (f.binary) return [el("ui-text", { emphasis: "low" }, [w.t("binaryFile", { path })])];
    if (f.noChange) {
      const showAll = (): void => {
        this.pick({ whitespace: "all" });
        this.host.reread();
      };
      return [el("ui-text", {}, [w.t("noChangeWs", { path, option })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("showAll")], { press: showAll })])];
    }
    const id = diffLoadedId("tab", path);
    if (f.tooLarge && kept().diffLoaded.get(id) !== true) {
      const load = (): void => {
        kept().diffLoaded.set(id, true);
        this.host.redraw();
      };
      return [el("ui-text", {}, [w.t("tooLarge", { path, limit: f.maxDiffKB })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("loadDiff")], { press: load })])];
    }
    return [this.diffNode(f)];
  }

  /** The diff: ui-diff draws its own count of changes, their previous and next, and its failures. */
  private diffNode(f: FileDiff): ElementNode<"ui-diff"> {
    const w = this.host.words();
    const { a, b } = diffSides(f, { a: w.t(`label.${f.a.ref}`), b: w.t(`label.${f.b.ref}`) });
    const side = this.host.place().side ?? "";
    this.node = el("ui-diff", { path: f.path, layout: this.layout ?? defaultLayout(this.host.size()), a, b, mode: "view", whitespace: isWhitespace(f.whitespace) ? f.whitespace : "all", keep: keepName("diff", side, f.path) }, [], {
      // The IDE layer of the working copy found a place: Files' tab opens it, as the editor's own does.
      navigate: ({ path, line }) => { navigate({ route: editorHref(path, line) }); },
      references: (found) => { this.host.references(found); },
    });
    return this.node;
  }
}
