// The Git tab's page for a file of the Review panel (`/w/<ws>/git/<path>?view=review&kind=…`): the
// file's diff as `review.file` gives it, in `ui-diff`, as the comparison's page does (compare.ts).
// The list of files and the ticks are the panel's; this page has the diff, its controls, and the
// file's state. Its sides are read through `side.open`: a commit's blob, the working folder's file
// (a Folder source), or nothing.

import { el, send, setProp, type DiffLayout, type DiffSide, type ElementNode, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import type { ReviewFile, ReviewRefused, ReviewSide } from "../shared/review.ts";
import { Backend, inFolder, type Outcome } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { withFolder } from "./folder.ts";
import { WHITESPACE, defaultLayout, isWhitespace, type Place } from "./model.ts";
import { pageHead, type HeadBar, type Page } from "./parts.ts";
import type { ReviewTarget } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

/** What the page needs from the tab. */
export interface ReviewHost {
  words(): Words;
  backend(): Backend;
  size(): ViewSize;
  redraw(): void;
  reload(): void;
}

export class ReviewSection {
  private readonly host: ReviewHost;
  private place: Place = { path: "", side: null };
  private file: Outcome<ReviewFile | ReviewRefused> | null = null;
  private loads = 0;
  private whitespace: string | null = null;
  private layout: DiffLayout | null = null;
  private readonly forced = new Set<string>();
  private diff: ElementNode<"ui-diff"> | null = null;

  constructor(host: ReviewHost) {
    this.host = host;
  }

  /** Another folder is looked at: drops the file and invalidates the reads under way. */
  reset(): void {
    this.loads += 1;
    this.file = null;
  }

  private target(): ReviewTarget | null {
    return this.place.review ?? null;
  }

  /** Reads the file the address names. */
  async load(place: Place): Promise<void> {
    const seq = ++this.loads;
    this.place = place;
    this.file = null;
    await this.read(seq);
  }

  private async read(seq: number): Promise<void> {
    const target = this.target();
    if (target === null || this.place.path === "") return;
    // The folder a Folder source names; the others read the folder the tab looks at (`withFolder`).
    const read = await this.host.backend().reviewFile(target.source, target.folder, this.place.path, undefined, this.whitespace);
    if (seq !== this.loads) return;
    this.file = read;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review-file", w.t("fileFailed", { path: this.place.path, reason: why }), () => void this.reread());
  }

  /** The page is being redrawn: the diff drawn before is gone from the tree, so it is no longer written to. */
  forget(): void {
    this.diff = null;
  }

  /** The view's width changed: the diff follows it until the person picks a layout. */
  resized(): void {
    if (this.layout === null && this.diff) send(setProp(this.diff, "layout", defaultLayout(this.host.size())));
  }

  draw(): Page {
    const w = this.host.words();
    this.diff = null;
    const target = this.target();
    const title = { title: this.place.path === "" ? w.t("rv.diff.title") : this.place.path, truncate: "middle" as const };
    if (target === null || this.place.path === "") return { head: pageHead(title), body: [el("ui-text", {}, [w.t("rv.diff.needSource")])] };
    const bar: HeadBar = {
      label: w.t("actionsLabel"),
      overflowLabel: w.t("moreActions"),
      items: [{ key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true } satisfies ToolbarItem],
      controls: this.controls(w),
      press: () => this.host.reload(),
    };
    const facts: ElementNode[] = [el("ui-text", { emphasis: "low" }, [this.what(w, target)])];
    const file = this.loaded();
    const badge = file === null || file.review === "unreviewed" ? undefined : { label: w.t(file.review === "modified" ? "rv.badge.modified" : "rv.badge.reviewed"), tone: file.review === "modified" ? ("warning" as const) : ("success" as const) };
    return { head: pageHead({ ...title, ...(badge ? { badge } : {}) }, facts, bar), body: this.body(w) };
  }

  /** The source in a line: the pull request, the two branches, or the folder and its base. */
  private what(w: Words, t: ReviewTarget): string {
    const s = t.source;
    if (s.kind === "pr") return w.t("rv.diff.pull", { number: s.number });
    if (s.kind === "branches") return w.t("rv.diff.range", { base: s.base, head: s.head });
    return w.t("rv.diff.folder", { folder: t.folder ?? w.t("rv.folder.main"), base: s.base });
  }

  /** The file read, when it was and the backend did not refuse it. */
  private loaded(): ReviewFile | null {
    return this.file?.ok && "a" in this.file.value ? this.file.value : null;
  }

  private controls(w: Words): ElementNode[] {
    const file = this.loaded();
    const chosen = this.whitespace ?? file?.whitespace ?? "all";
    return [
      el("ui-segmented", { label: w.t("layout"), collapse: true, value: this.layout ?? defaultLayout(this.host.size()), options: [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }] }, [], {
        change: ({ value }) => {
          this.layout = value === "inline" ? "inline" : "split";
          if (this.diff) send(setProp(this.diff, "layout", this.layout));
        },
      }),
      el("ui-select", { label: w.t("whitespace"), value: chosen, options: WHITESPACE.map((v) => ({ value: v, label: w.t(`ws.${v}`) })) }, [], {
        change: ({ value }) => {
          if (!isWhitespace(value)) return;
          this.whitespace = value;
          void this.reread();
        },
      }),
    ];
  }

  private async reread(): Promise<void> {
    const seq = ++this.loads;
    this.file = null;
    this.host.redraw();
    await this.read(seq);
    if (seq === this.loads) this.host.redraw();
  }

  private body(w: Words): ElementNode[] {
    const path = this.place.path;
    if (this.file === null) return [el("ui-spinner", { label: w.t("loading") })];
    // The failure was told in a toast (read): here, what is missing.
    if (!this.file.ok || failureOf(w, this.file) !== null) return [notLoaded(w, "missing.diff", () => void this.reread())];
    const f = this.file.value;
    if (!("a" in f)) return [el("ui-text", { tone: "warning" }, [w.maybe(`rv.state.${f.state}`, f.message)]), el("ui-text", { size: "small" }, [f.message])];
    if (f.submodule) return [el("ui-text", { emphasis: "low" }, [w.t("submoduleFile", { path })])];
    if (f.binary) return [el("ui-text", { emphasis: "low" }, [w.t("binaryFile", { path })])];
    if (f.noChange) {
      const option = w.t(`ws.${isWhitespace(f.whitespace) ? f.whitespace : "all"}`);
      return [
        el("ui-text", {}, [w.t("noChangeWs", { path, option })]),
        el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("showAll")], {
            press: () => {
              this.whitespace = "all";
              void this.reread();
            },
          })]),
      ];
    }
    if (f.tooLarge && !this.forced.has(path)) {
      return [
        el("ui-text", {}, [w.t("tooLarge", { path, limit: f.maxDiffKB })]),
        el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("loadDiff")], {
            press: () => {
              this.forced.add(path);
              this.host.redraw();
            },
          })]),
      ];
    }
    const target = this.target();
    const a = this.side(f.a, w.t("rv.diff.label.base", { short: (f.a.commit ?? "").slice(0, 7) }), target, w);
    const b = this.side(f.b, f.b.ref === "worktree" ? w.t("rv.diff.label.worktree") : w.t("rv.diff.label.head", { ref: this.headName(target) }), target, w);
    this.diff = el("ui-diff", { path: f.path, layout: this.layout ?? defaultLayout(this.host.size()), a, b, mode: "view", whitespace: isWhitespace(f.whitespace) ? f.whitespace : "all" });
    return [this.diff];
  }

  private headName(t: ReviewTarget | null): string {
    return t?.source.kind === "branches" ? t.source.head : "";
  }

  /** A side `ui-diff` reads through `side.open`: a commit's blob, the working file, or nothing. */
  private side(s: ReviewSide, label: string, target: ReviewTarget | null, w: Words): DiffSide {
    // A Folder source names its worktree; the others read the folder the tab looks at.
    const named = <T extends Record<string, unknown>>(args: T): T & { folder?: string } => (target?.source.kind === "folder" ? inFolder(args, target.folder) : withFolder(args));
    if (s.ref === "commit" && s.commit !== undefined) return { label, source: "side", args: named({ path: s.path, ref: "commit", commit: s.commit }) };
    if (s.ref === "worktree") return { label, source: "side", args: named({ path: s.path, ref: "worktree" }) };
    return { label: w.t("label.empty"), source: "side", args: named({ path: s.path, ref: "empty" }) };
  }
}
