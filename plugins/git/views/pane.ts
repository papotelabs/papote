// The Changes pane (wiki: Git plugin › The tab and the panes), in the Git tab's rail (`bar:
// tab:git`): the branch, then the groups Conflicts, Staged, Changes and Untracked, each row with
// its status letter and counts; a row is a link to its file's diff in the tab. Read-only (slice
// G1): no Stage, Unstage, Discard or commit box. At most `maxStatusFiles` files are listed; above
// it the pane says how many there are and offers a filter. A pane does not know its workspace's
// address, so every row is a `papote:git/…` link. It reads the repository when it starts, on
// Refresh, and when another of Git's views read something new (the notice `changes`): plugins
// have no file watcher yet.

import { ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ChangeRow, Changes, ChangesOk, DiffSideName } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { diffHref, groupsOf, letterTone, routePlace, splitPath, type Place } from "./model.ts";
import { branchLine, letterBadge, stateNotice } from "./parts.ts";
import { words, type Words } from "./strings.ts";

/** How long the filter waits after a key before it reads the repository again. */
const FILTER_DELAY_MS = 250;

class ChangesPane {
  private w: Words;
  private backend: Backend;
  private changes: Changes | null = null;
  private error: string | null = null;
  private filter = "";
  private place: Place | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private filterBox: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  private asked = 0;
  /** Reads under way: a notice that comes meanwhile is about one of them, and is not followed. */
  reading = 0;
  private filterShown = false;
  private typing: ReturnType<typeof setTimeout> | null = null;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.mount();
  }

  setRoute(context: Record<string, unknown>): void {
    this.place = routePlace(context);
  }

  get fingerprint(): string | null {
    return this.changes?.state === "ok" ? this.changes.fingerprint : null;
  }

  async load(): Promise<void> {
    const seq = ++this.asked;
    this.reading += 1;
    const read = await this.backend.changes(this.filter).finally(() => (this.reading -= 1));
    if (seq !== this.asked) return;
    this.changes = read.ok ? read.value : this.changes;
    this.error = read.ok ? null : read.reason;
    this.render();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.filterShown = this.needsFilter();
    this.filterBox = el("ui-stack", { gap: 0 }, this.filterShown ? [this.filterField()] : []);
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    this.root = el("ui-stack", { gap: 2, pad: 2 }, [this.filterBox, this.body]);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  render(): void {
    if (!this.root || !this.body || !this.filterBox) return;
    const out: MutationRecord[] = [];
    // The filter field stays once shown: drawing it again would take the person's focus away.
    if (this.needsFilter() && !this.filterShown) {
      this.filterShown = true;
      out.push(insert(this.filterBox, 0, this.filterField()));
    }
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    out.push(remove(this.root, 1), insert(this.root, 1, this.body));
    send(...out);
  }

  private needsFilter(): boolean {
    return this.filter !== "" || (this.changes?.state === "ok" && this.changes.truncated);
  }

  private filterField(): ElementNode<"ui-text-field"> {
    return el("ui-text-field", { label: this.w.t("filterLabel"), placeholder: this.w.t("filterPlaceholder"), value: this.filter }, [], {
      input: ({ value }) => {
        this.filter = value;
        // Each read runs git a few times: wait until the typing pauses.
        if (this.typing !== null) clearTimeout(this.typing);
        this.typing = setTimeout(() => {
          this.typing = null;
          void this.load();
        }, FILTER_DELAY_MS);
      },
    });
  }

  private refreshButton(): ElementNode<"ui-icon-button"> {
    return el("ui-icon-button", { icon: "refresh-cw", label: this.w.t("refreshLabel"), size: "small" }, [], { press: () => void this.load() });
  }

  private draw(): ElementNode[] {
    const w = this.w;
    if (this.changes === null) {
      if (this.error === null) return [el("ui-spinner", { label: w.t("loading") })];
      return [el("ui-text", { tone: "danger" }, [w.t("loadFailed", { reason: this.error })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("tryAgain")], { press: () => void this.load() })])];
    }
    if (this.changes.state !== "ok") return [...stateNotice(w, this.changes), el("ui-row", {}, [el("ui-button", { size: "small", icon: "refresh-cw" }, [w.t("refresh")], { press: () => void this.load() })])];
    const changes = this.changes;
    const nodes: ElementNode[] = [el("ui-row", { gap: 1, align: "center", justify: "between" }, [branchLine(w, changes), this.refreshButton()])];
    if (this.error !== null) nodes.push(el("ui-text", { tone: "danger", size: "small" }, [w.t("loadFailed", { reason: this.error })]));
    if (changes.operation) nodes.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("operation", { operation: changes.operation })]));
    nodes.push(...this.counts(changes));
    for (const group of groupsOf(changes)) {
      if (group.rows.length === 0) continue;
      nodes.push(
        el("ui-row", { gap: 1, align: "center", padBlock: 1 }, [el("ui-text", { emphasis: "high", size: "small" }, [w.t(`group.${group.side}`)]), el("ui-badge", {}, [new Intl.NumberFormat(w.locale).format(group.rows.length)])]),
      );
      for (const row of group.rows) nodes.push(this.row(row, group.side));
    }
    return nodes;
  }

  private counts(changes: ChangesOk): ElementNode[] {
    const w = this.w;
    if (changes.files === 0) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("nothingChanged")])];
    const out: ElementNode[] = [];
    if (this.filter.trim() !== "" && changes.matched === 0) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("noMatch", { filter: this.filter.trim() })]));
    else if (this.filter.trim() !== "") out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("matchedOf", { matched: changes.matched, total: changes.files })]));
    else out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.plural("files", changes.files)]));
    if (changes.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("listedOf", { listed: changes.listed, total: changes.matched })]));
    if (changes.more) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("moreThan")]));
    return out;
  }

  private row(row: ChangeRow, side: DiffSideName): ElementNode {
    const w = this.w;
    const { name, dir } = splitPath(row.path);
    const current = this.place !== null && this.place.path === row.path && (this.place.side ?? side) === side;
    const title = current ? el("ui-text", { emphasis: "high" }, [name]) : el("ui-link", { href: diffHref(row.path, side) }, [name]);
    // The second line: the folder, the old path of a rename, the counts. The letter alone at the
    // end, so a narrow pane never squeezes the numbers.
    const facts: ElementNode[] = [];
    if (dir !== "") facts.push(el("ui-text", { emphasis: "low", size: "small" }, [dir]));
    if (row.from !== undefined) facts.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("renamedFrom", { from: row.from })]));
    if (row.binary) facts.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("binary")]));
    else if (row.submodule) facts.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("submodule")]));
    else {
      if (row.added !== undefined && row.added > 0) facts.push(el("ui-text", { tone: "success", size: "small" }, [w.t("added", { count: row.added })]));
      if (row.removed !== undefined && row.removed > 0) facts.push(el("ui-text", { tone: "danger", size: "small" }, [w.t("removed", { count: row.removed })]));
    }
    const start = el("ui-stack", { gap: 0 }, facts.length === 0 ? [title] : [title, el("ui-row", { gap: 1, align: "center", wrap: true }, facts)]);
    return el("ui-row", { gap: 2, align: "center", justify: "between" }, [start, letterBadge(row.letter, letterTone(row.letter, side))]);
  }
}

let pane: ChangesPane | null = null;

onInit(async (context, init) => {
  pane = new ChangesPane(init.locale);
  pane.setRoute(context);
  pane.mount();
  await pane.load();
});

onContext((context) => {
  if (!pane) return;
  // A move of the work area only marks another row; the repository is read on Refresh.
  pane.setRoute(context);
  pane.render();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
});

onViewEvent("changes", (data) => {
  const fingerprint = typeof data === "object" && data !== null ? (data as Record<string, unknown>).fingerprint : null;
  if (pane?.reading === 0 && fingerprint !== pane.fingerprint) void pane.load();
});

// A branch switched, created or fetched (the branch switcher): the files may differ now.
onViewEvent("branch", () => {
  if (pane?.reading === 0) void pane.load();
});
