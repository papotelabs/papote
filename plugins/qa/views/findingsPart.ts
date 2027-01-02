// The findings of every run, as the tab's centre shows them: the filters (kept, keptUi.ts), the
// table and the selected finding's detail, and what their buttons do (fix, mark fixed, ignore,
// restore). The tab owns the data and the address; this holds the filters and the selection.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Finding, FindingKind, FindingState, RunRow, Severity } from "../shared/types.ts";
import { detailView, type DetailActions } from "./detail.ts";
import { TOAST } from "./failures.ts";
import { filterBar, findingsTable, type FindingsActions } from "./findings.ts";
import { fixFindings } from "./fixRun.ts";
import { writeFinding } from "./findingWrite.ts";
import { filtersOf, keepIn, keptFilters, keptOfFilters } from "./keptUi.ts";
import { applyFilters, toggled, type Filters } from "./model.ts";
import type { Strings } from "./strings.ts";

type Tail<T extends unknown[]> = T extends [unknown, ...infer R] ? R : never;

/** What the part needs of the tab. */
export interface FindingsHost {
  strings(): Strings;
  findings(): readonly Finding[];
  runs(): readonly RunRow[];
  /** Opens the Ignore dialog for `finding`. */
  askIgnore(finding: Finding): void;
  /** Something the part holds changed: the tab draws again (`shown`: what the address shows changed). */
  changed(shown: boolean): void;
}

export class FindingsPart {
  /** The finding whose detail shows. */
  selected: string | null = null;
  readonly actions: FindingsActions & DetailActions;
  private readonly host: FindingsHost;
  private current: Filters;

  constructor(host: FindingsHost) {
    this.host = host;
    this.current = filtersOf(keptFilters.get());
    const write = (...args: Tail<Parameters<typeof writeFinding>>): Promise<boolean> => writeFinding(host.strings(), ...args);
    this.actions = {
      toggleKind: (kind: FindingKind) => this.change({ kinds: toggled(this.current.kinds, kind) }),
      toggleSeverity: (severity: Severity) => this.change({ severities: toggled(this.current.severities, severity) }),
      setState: (state: FindingState | "all") => this.change({ state }),
      setShowIgnored: (showIgnored: boolean) => this.change({ showIgnored }),
      select: (id: string) => {
        this.selected = id;
        host.changed(true);
      },
      fix: (finding) => void fixFindings(host.strings(), [finding]),
      markFixed: (finding) => void write("markFixed", { id: finding.id }, finding, "markingFixed", "markedFixed", "markFixedFailed", TOAST.markFixed),
      ignore: (finding) => host.askIgnore(finding),
      restore: (finding) => void write("restore", { id: finding.id }, finding, "restoring", "restored", "restoreFailed", TOAST.restore),
    };
  }

  /** The filters, as kept (read again once the kept values are loaded). */
  get filters(): Filters {
    return this.current;
  }

  /** Takes the kept filters again (after they were loaded). */
  reload(): void {
    this.current = filtersOf(keptFilters.get());
  }

  /** The new findings the filters show: what Fix all sends. */
  fixable(): Finding[] {
    return applyFilters(this.host.findings(), this.current).filter((f) => f.state === "new");
  }

  /** A selected finding that is gone is no longer selected. */
  forgetGone(): void {
    if (this.selected !== null && !this.host.findings().some((f) => f.id === this.selected)) this.selected = null;
  }

  /** What the pane draws from: it is drawn again when this changes. */
  sig(): string {
    const f = this.current;
    return JSON.stringify(["findings", this.host.findings(), [...f.kinds], [...f.severities], f.state, f.showIgnored, this.selected, this.host.runs()]);
  }

  /** The filters, the table and the selected finding's detail. */
  pane(): ElementNode {
    const s = this.host.strings();
    const findings = this.host.findings();
    const chosenOne = findings.find((f) => f.id === this.selected);
    const rows = applyFilters(findings, this.current);
    return el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-heading", { level: 3 }, [s.t("findings")]),
      filterBar(s, this.current, findings.filter((f) => f.state === "ignored").length, this.actions),
      findingsTable(s, rows, this.selected, this.actions),
      ...(chosenOne ? [detailView(s, chosenOne, this.actions, this.host.runs())] : []),
    ]);
  }

  private change(next: Partial<Filters>): void {
    this.current = { ...this.current, ...next };
    keepIn(keptFilters, keptOfFilters(this.current));
    this.host.changed(false);
  }
}
