// The QA tab: a scenario runner modelled on the Runner's. On the left (scenarioList.ts) the header
// (New scenario, Run all, Fix all), a filter and the scenarios, each with its last result and a Run
// button; in the centre the selected scenario with its results and their findings
// (scenarioDetail.ts), the form of New scenario and Edit (scenarioForm.ts), or the findings of every
// run (filters, table, detail). At the compact size the list and the centre take turns. Run starts
// the QA agent in a conversation of its own (runScenarios.ts); Fix and Fix all start fix
// conversations (fixRun.ts). The backend sends `changed` after each change: the tab reads again.
// What fails (a read, a save, an ignore) is told in a toast or inline in the form, never drawn
// elsewhere (failures.ts). Bundled into dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, call, el, fail, insert, onEnvironmentChange, onInit, onViewEvent, reason, remove, send, tellWrite, toast,
  type ElementNode,
} from "@papote/plugin/view";
import { CHANGED, type Finding, type FindingKind, type FindingState, type RunRow, type ScenarioInput, type ScenarioRow, type Severity } from "../shared/types.ts";
import { detailView, type DetailActions } from "./detail.ts";
import { TOAST, again } from "./failures.ts";
import { filterBar, findingsTable, type FindingsActions } from "./findings.ts";
import { fixFindings } from "./fixRun.ts";
import { ignoreDialog, type IgnoreDialog } from "./ignoreDialog.ts";
import { layoutOf, type Layout } from "./layout.ts";
import {
  NO_FILTERS, NO_SCENARIO_FILTER, applyFilters, filterScenarios, readFindings, readRuns, readScenarios, tagsOf, toggled,
  type Filters, type ScenarioFilter,
} from "./model.ts";
import { Place } from "./place.ts";
import { runScenarios } from "./runScenarios.ts";
import { deleteDialog, scenarioDetail, type ScenarioActions } from "./scenarioDetail.ts";
import { ScenarioForm } from "./scenarioForm.ts";
import { ScenarioList, type ListHooks } from "./scenarioList.ts";
import { strings, type Key, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let compact = false;
let scenarios: ScenarioRow[] = [];
let problems: { file: string; problem: string }[] = [];
/** The runs of the selected scenario, newest first. */
let runs: RunRow[] = [];
let findings: Finding[] = [];
let loaded = false;
/** The last read failed (and nothing was read before). */
let loadError: string | null = null;
/** The selected scenario's id. */
let selected: string | null = null;
/** The centre shows the findings of every run instead of a scenario. */
let showFindings = false;
let filter: ScenarioFilter = NO_SCENARIO_FILTER;
let filters: Filters = NO_FILTERS;
let selectedFinding: string | null = null;
let form: { form: ScenarioForm; id: number } | null = null;
let formCount = 0;
let deleting: ScenarioRow | null = null;
let readSeq = 0;
const loadRead = new ReadTeller(TOAST.load);

/** What is drawn now; the whole tree is built again when the layout changes. */
let layoutKey = "";
let list: ScenarioList | null = null;
let centre: Place | null = null;
let dialog: Place | null = null;
let ignorePrompt: IgnoreDialog | null = null;

const current = (): ScenarioRow | undefined => scenarios.find((x) => x.id === selected);
const shown = (): ScenarioRow[] => filterScenarios(scenarios, filter);
/** The new findings the filters show: what Fix all sends. */
const fixable = (): Finding[] => applyFilters(findings, filters).filter((f) => f.state === "new");

// ---- reading -------------------------------------------------------------------------------

/** The scenario the centre shows after a read: the selected one when it is still there, else (at a regular width) the first. */
function chosen(list: readonly ScenarioRow[]): string | null {
  if (selected !== null && list.some((x) => x.id === selected)) return selected;
  return !compact && !showFindings && form === null ? (list[0]?.id ?? null) : null;
}

type Read = { problems: typeof problems; scenarios: ScenarioRow[]; findings: Finding[]; runs: RunRow[]; pick: string | null } | string;

/** The backend's answers, checked; or why they could not be read, as the toast says it. */
async function readNow(): Promise<Read> {
  const unreadable = s.t("loadFailed", { reason: s.t("unreadable") });
  try {
    const [a, b] = await Promise.all([call("scenarios", {}), call("findings", {})]);
    const list = readScenarios(a);
    const all = readFindings(b);
    if (list === null || all === null) return unreadable;
    const pick = chosen(list.scenarios);
    const got = pick === null ? [] : readRuns(await call("runs", { scenario: pick }));
    if (got === null) return unreadable;
    return { problems: list.problems, scenarios: list.scenarios, findings: all, runs: got, pick };
  } catch (error) {
    return s.t("loadFailed", { reason: reason(error) });
  }
}

/** Reads, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  const seq = ++readSeq;
  const answer = await readNow();
  if (seq !== readSeq) return;
  loadRead.end(typeof answer === "string" ? answer : null, asked, again(s, () => void refresh(true)));
  if (typeof answer === "string") {
    // What was read before stays; with nothing, the page says it is not loaded.
    loadError = loaded ? null : answer;
    if (loadError !== null) render();
    return;
  }
  loadError = null;
  loaded = true;
  ({ problems, scenarios, findings } = answer);
  if (selected !== null && selected !== answer.pick && scenarios.some((x) => x.id === selected)) {
    // The person selected another scenario while this was read: its runs are read for it.
    void loadRuns(selected);
  } else {
    selected = answer.pick;
    runs = answer.runs;
  }
  if (selectedFinding && !findings.some((f) => f.id === selectedFinding)) selectedFinding = null;
  render();
}

/** Reads the runs of scenario `id`, for the centre. */
async function loadRuns(id: string): Promise<void> {
  try {
    const got = readRuns(await call("runs", { scenario: id }));
    if (got === null) throw new Error(s.t("unreadable"));
    if (selected === id) {
      runs = got;
      render();
    }
  } catch (error) {
    loadRead.end(s.t("runsFailed", { reason: reason(error) }), false, again(s, () => void loadRuns(id)));
  }
}

// ---- actions ---------------------------------------------------------------------------------

/** Shows scenario `id` (null: none) in the centre. */
function select(id: string | null): void {
  form = null;
  showFindings = false;
  if (id !== selected) runs = [];
  selected = id;
  render();
  if (id !== null) void loadRuns(id);
}

function openFindings(): void {
  form = null;
  showFindings = true;
  render();
}

function openForm(editing: ScenarioRow | null): void {
  form = { form: makeForm(editing), id: ++formCount };
  render();
}

function makeForm(editing: ScenarioRow | null, start?: ConstructorParameters<typeof ScenarioForm>[3]): ScenarioForm {
  return new ScenarioForm(editing, s, { save: (input) => void save(input), cancel: () => { form = null; render(); } }, start);
}

/** Saves through the backend; its refusal stays in the form. A saved scenario is shown, a proposed one accepted. */
async function save(input: ScenarioInput): Promise<void> {
  const open = form;
  if (!open) return;
  open.form.setSaving(true);
  try {
    const saved = await call<{ id?: unknown }>("saveScenario", { ...input });
    const id = typeof saved?.id === "string" ? saved.id : (input.id ?? null);
    if (form === open) {
      form = null;
      showFindings = false;
      if (id !== selected) runs = [];
      selected = id;
    }
    render();
    await refresh();
  } catch (error) {
    if (form === open) {
      open.form.setSaving(false);
      open.form.showError(s.t("saveFailed", { reason: reason(error) }));
    }
  }
}

async function confirmDelete(): Promise<void> {
  const gone = deleting;
  deleting = null;
  render();
  if (!gone) return;
  try {
    await call("deleteScenario", { id: gone.id });
    toast(s.t("deleted", { name: gone.name }), { id: TOAST.delete });
    if (selected === gone.id) select(null);
    await refresh();
  } catch (error) {
    fail(s.t("deleteFailed", { name: gone.name, reason: reason(error) }), { id: TOAST.delete });
  }
}

const runOne = (scenario: ScenarioRow): Promise<number> => runScenarios(s, [{ id: scenario.id, name: scenario.name }]);

const scenarioActions: ScenarioActions = {
  run: (scenario) => void runOne(scenario),
  edit: (scenario) => openForm(scenario),
  askDelete: (scenario) => { deleting = scenario; render(); },
  confirmDelete: () => void confirmDelete(),
  cancelDelete: () => { deleting = null; render(); },
};

function change(next: Partial<Filters>): void {
  filters = { ...filters, ...next };
  render();
}

const findingActions: FindingsActions & DetailActions = {
  toggleKind: (kind: FindingKind) => change({ kinds: toggled(filters.kinds, kind) }),
  toggleSeverity: (severity: Severity) => change({ severities: toggled(filters.severities, severity) }),
  setState: (state: FindingState | "all") => change({ state }),
  setShowIgnored: (showIgnored: boolean) => change({ showIgnored }),
  select: (id: string) => {
    selectedFinding = id;
    render();
  },
  fix: (finding) => void fixFindings(s, [finding]),
  markFixed: (finding) => void write("markFixed", { id: finding.id }, finding, "markingFixed", "markedFixed", "markFixedFailed", TOAST.markFixed),
  ignore: (finding) => ignorePrompt?.open(finding),
  restore: (finding) => void write("restore", { id: finding.id }, finding, "restoring", "restored", "restoreFailed", TOAST.restore),
};

const listHooks: ListHooks = {
  select: (id) => select(id),
  run: (scenario) => void runOne(scenario),
  newScenario: () => openForm(null),
  runAll: () => void runScenarios(s, shown().map((x) => ({ id: x.id, name: x.name }))),
  fixAll: () => void fixFindings(s, fixable()),
  showFindings: () => openFindings(),
  setText: (text) => {
    filter = { ...filter, text };
    render();
  },
  toggleTag: (tag) => {
    filter = { ...filter, tags: toggled(filter.tags, tag) };
    render();
  },
};

/** Ignores `finding` for `why`; answers whether the backend took it. Not ignored, the toast says why and the dialog stays. */
async function ignore(finding: Finding, why: string): Promise<boolean> {
  return write("ignore", { id: finding.id, reason: why }, finding, "ignoring", "ignored", "ignoreFailed", TOAST.ignore);
}

/** Calls the backend's `method`, telling its start when slow and how it ended; answers whether it worked. */
async function write(
  method: string, args: Record<string, unknown>, finding: Finding,
  starting: Key, done: Key, failed: Key, id: string,
): Promise<boolean> {
  const telling = tellWrite(id, s.t(starting, { title: finding.title }));
  try {
    await call(method, args);
    const text = s.t(done, { title: finding.title });
    if (!telling.done(text)) toast(text, { id });
    // The backend's `changed` event redraws.
    return true;
  } catch (error) {
    telling.failed(s.t(failed, { title: finding.title, reason: reason(error) }));
    return false;
  }
}

// ---- drawing ---------------------------------------------------------------------------------

function render(): void {
  const layout = layoutOf({
    loaded, loadError, scenarioCount: scenarios.length, compact, formOpen: form !== null, centre: selected !== null || showFindings,
  });
  const key = JSON.stringify([layout.kind, s.locale, layout.kind === "split" ? layout.panes : layout.text]);
  if (key !== layoutKey) build(layout, key);
  const rows = shown();
  list?.update({
    rows, total: scenarios.length, selected: showFindings ? null : selected, tags: tagsOf(scenarios), chosenTags: filter.tags,
    filterText: filter.text, problems, runCount: rows.length, fixCount: fixable().length,
    findingCount: applyFilters(findings, NO_FILTERS).length, findingsOpen: showFindings,
  });
  drawCentre();
  const gone = deleting;
  dialog?.set(gone ? `delete:${gone.id}` : "", () => (gone ? deleteDialog(s, gone, scenarioActions) : null));
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds. */
function build(layout: Layout, key: string): void {
  const hadRoot = layoutKey !== "";
  layoutKey = key;
  list = null;
  centre = null;
  if (form) form = { form: makeForm(form.form.editing, form.form.values()), id: ++formCount };
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  ignorePrompt = ignoreDialog(s, ignore);
  const body = layout.kind === "split" ? split(layout.panes) : layout.node(s, () => openForm(null), () => void refresh(true));
  // The body straight under the root: a `ui-scroll` or `ui-splitter` fills the tab only there.
  send(
    ...(hadRoot ? [remove(ROOT_ID, 2), remove(ROOT_ID, 1), remove(ROOT_ID, 0)] : []),
    insert(ROOT_ID, 0, body), insert(ROOT_ID, 1, dialogNode), insert(ROOT_ID, 2, ignorePrompt.node),
  );
}

function split(panes: "both" | "list" | "detail"): ElementNode {
  const left = (): ElementNode => {
    list = new ScenarioList(listHooks, s, filter.text);
    return list.node;
  };
  if (panes === "list") return left();
  const host = el("ui-stack", { gap: 0 }, []);
  centre = new Place(host);
  if (panes === "both") return el("ui-splitter", { label: s.t("splitter"), value: 34, min: 20, max: 60 }, [left(), el("ui-scroll", { label: s.t("title") }, [host])]);
  // The centre alone: the way back scrolls with it.
  const back = el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [s.t("back")], { press: () => select(null) })]);
  return el("ui-scroll", { label: s.t("title") }, [back, host]);
}

/** The findings of every run: the filters, the table and the selected one's detail. */
function findingsPane(): ElementNode {
  const chosenOne = findings.find((f) => f.id === selectedFinding);
  const rows = applyFilters(findings, filters);
  return el("ui-stack", { gap: 3, pad: 4 }, [
    el("ui-heading", { level: 3 }, [s.t("findings")]),
    filterBar(s, filters, findings.filter((f) => f.state === "ignored").length, findingActions),
    findingsTable(s, rows, selectedFinding, findingActions),
    ...(chosenOne ? [detailView(s, chosenOne, findingActions, runs)] : []),
  ]);
}

/** Draws what the centre shows: the form, the findings, the selected scenario, or a hint. */
function drawCentre(): void {
  if (!centre) return;
  const open = form;
  if (open) {
    centre.set(`form:${open.id}`, () => open.form.node);
    return;
  }
  if (showFindings) {
    const sig = JSON.stringify(["findings", findings, [...filters.kinds], [...filters.severities], filters.state, filters.showIgnored, selectedFinding, runs]);
    centre.set(sig, findingsPane);
    return;
  }
  const scenario = current();
  if (scenario) {
    centre.set(JSON.stringify(["scenario", scenario, runs, findings]), () => scenarioDetail(s, scenario, runs, findings, { ...scenarioActions, ...findingActions }));
    return;
  }
  centre.set("hint", () => el("ui-empty", { title: s.t("selectTitle"), text: s.t("selectText"), icon: "bug" }, []));
}

// ---- the shell -------------------------------------------------------------------------------

onViewEvent(CHANGED, () => refresh());

onEnvironmentChange(({ locale, size }) => {
  s = strings(locale);
  compact = size === "compact";
  layoutKey = layoutKey === "" ? "" : "changed";
  render();
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  render();
  await refresh();
});
