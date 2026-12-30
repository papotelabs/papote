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
  ROOT_ID, ReadTeller, call, el, fail, insert, onEnvironmentChange, onInit, onViewEvent, reason, remove, send, toast,
  type ElementNode,
} from "@papote/plugin/view";
import { CHANGED, type Finding, type FindingKind, type FindingState, type RunRow, type ScenarioInput, type ScenarioRow, type Severity } from "../shared/types.ts";
import { detailView, type DetailActions } from "./detail.ts";
import { TOAST, again } from "./failures.ts";
import { filterBar, findingsTable, type FindingsActions } from "./findings.ts";
import { fixFindings } from "./fixRun.ts";
import { writeFinding } from "./findingWrite.ts";
import { ignoreDialog, type IgnoreDialog } from "./ignoreDialog.ts";
import { NO_PLACES, layoutOf, splitTree, type Layout } from "./layout.ts";
import {
  CONVERSATIONS_CHANGED, NO_FILTERS, NO_SCENARIO_FILTER, applyFilters, filterScenarios, readFindings, readRuns, readScenarios, runGoingOn, tagsOf,
  toggled, type Filters, type ScenarioFilter,
} from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { runScenarios } from "./runScenarios.ts";
import { deleteDialog, scenarioDetail, selectionPane, type ScenarioActions } from "./scenarioDetail.ts";
import { createFolder, deleteFolder, moveScenarios, renameFolder } from "./folderOps.ts";
import { movePrompt, newFolderPrompt, renameFolderPrompt } from "./folderPrompts.ts";
import { promptDialog, type Prompt } from "./promptDialog.ts";
import { ScenarioForm, draftOf } from "./scenarioForm.ts";
import { ScriptNames } from "./runnerScripts.ts";
import type { ListHooks, ScenarioList } from "./scenarioList.ts";
import { folderMenu, scenarioMenu, type FolderActions, type MenuActions } from "./scenarioMenu.ts";
import { strings, type Strings } from "./strings.ts";
import { dirOfKey, idsOfKeys, isDirKey, isEmptyDir, underDir, withParents } from "./tree.ts";

type Tail<T extends unknown[]> = T extends [unknown, ...infer R] ? R : never;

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
/** The Runner's scripts the form offers, read again each time it opens. */
const scriptNames = new ScriptNames();
/** What the Delete confirmation is about: one scenario, or the selection. */
let deleting: ScenarioRow[] = [];
/** Every scenario selected in the list (`selected` is the last of them, which the centre shows). */
let picked: string[] = [];
/** The right-click menu open: what it acts on (scenarios, or the folder `folder`, "" below the rows) and where. */
let menu: { targets: ScenarioRow[]; folder: string | null; at: { x: number; y: number }; id: number } | null = null;
/** Every folder that exists, and the ones the person closed (kept for the session). */
let dirs: string[] = [];
const collapsed = new Set<string>();
/** The one-field dialog open (move, new folder, rename). */
let prompt: { prompt: Prompt; id: number } | null = null;
let openCount = 0; // numbers each menu and prompt opened, so each draws anew
let readSeq = 0;
const loadRead = new ReadTeller(TOAST.load);

/** What is drawn now; the whole tree is built again when the layout changes. */
let layoutKey = "";
let list: ScenarioList | null = null;
/** Side by side, the right region: it holds the form, or the scroll box of `centre`. */
let side: Place | null = null;
let centre: Place | null = null;
let dialog: Place | null = null;
let menuPlace: Place | null = null;
let promptPlace: Place | null = null;
let ignorePrompt: IgnoreDialog | null = null;

const current = (): ScenarioRow | undefined => scenarios.find((x) => x.id === selected);
const shown = (): ScenarioRow[] => filterScenarios(scenarios, filter);
/** The selected scenarios the list shows, in its order. */
const pickedRows = (): ScenarioRow[] => shown().filter((x) => picked.includes(x.id));
/** The ids the list draws selected: the selection, in the order the list reported it. */
const marked = (): string[] => (showFindings ? [] : picked.filter((id) => scenarios.some((x) => x.id === id)));
const named = (rows: readonly ScenarioRow[]) => rows.map((x) => ({ id: x.id, name: x.name }));
/** The new findings the filters show: what Fix all sends. */
const fixable = (): Finding[] => applyFilters(findings, filters).filter((f) => f.state === "new");

// ---- reading -------------------------------------------------------------------------------

/** The scenario the centre shows after a read: the selected one when it is still there, else (at a regular width) the first. */
function chosen(list: readonly ScenarioRow[]): string | null {
  if (selected !== null && list.some((x) => x.id === selected)) return selected;
  return !compact && !showFindings && form === null ? (list[0]?.id ?? null) : null;
}

type Read = { problems: typeof problems; scenarios: ScenarioRow[]; dirs: string[]; findings: Finding[]; runs: RunRow[]; pick: string | null } | string;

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
    return { problems: list.problems, scenarios: list.scenarios, dirs: list.dirs, findings: all, runs: got, pick };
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
  ({ problems, scenarios, dirs, findings } = answer);
  if (selected !== null && selected !== answer.pick && scenarios.some((x) => x.id === selected)) {
    // The person selected another scenario while this was read: its runs are read for it.
    void loadRuns(selected);
  } else {
    const before = selected;
    selected = answer.pick;
    runs = answer.runs;
    picked = picked.filter((id) => scenarios.some((x) => x.id === id));
    // A scenario chosen for the centre (the first, at the start) is selected too.
    if (selected !== before && selected !== null && picked.length === 0) picked = [selected];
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

/** Shows scenario `id` (null: none) in the centre, and selects it alone unless `keep` (it is one of the selection). */
function select(id: string | null, keep = false): void {
  form = null;
  showFindings = false;
  if (id !== selected) runs = [];
  selected = id;
  if (!keep) picked = id === null ? [] : [id];
  render();
  if (id !== null) void loadRuns(id);
}

/** Opens (`open`) or closes folder `path` in the list. */
function toggleDir(path: string, open: boolean): void {
  if (open) collapsed.delete(path);
  else collapsed.add(path);
  render();
}

/**
 * The list's selection changed (`keys`: scenario ids and folder keys; a folder stands for the scenarios
 * under it): the centre shows the last scenario. Nothing selected leaves the centre as it is. A plain
 * click on a folder also opens or closes it.
 */
function pick(keys: string[], plain = false): void {
  const only = keys.length === 1 ? keys[0] : undefined;
  if (plain && only !== undefined && isDirKey(only)) toggleDir(dirOfKey(only), collapsed.has(dirOfKey(only)));
  const ids = idsOfKeys(keys, shown());
  const last = ids.at(-1);
  picked = ids;
  if (last === undefined) render();
  else select(last, true);
}

/** A right-click on row `key`: a folder (or below the rows) opens the folder menu; a scenario's acts on the selection when the row is part of it, else on that row, which becomes the selection. */
function openMenu(key: string | undefined, at: { x: number; y: number }): void {
  if (key === undefined || isDirKey(key)) {
    menu = { targets: [], folder: key === undefined ? "" : dirOfKey(key), at, id: ++openCount };
    render();
    return;
  }
  const row = scenarios.find((x) => x.id === key);
  if (!row) return;
  if (!picked.includes(row.id)) select(row.id);
  const rows = pickedRows();
  menu = { targets: rows.length > 0 ? rows : [row], folder: null, at, id: ++openCount };
  render();
}

/** Opens the one-field dialog for `next`. */
function ask(next: Prompt): void {
  prompt = { prompt: next, id: ++openCount };
  render();
}

/** Moves `rows` to folder `dir`; the selection follows them to their new ids. */
async function moveTo(rows: readonly ScenarioRow[], dir: string): Promise<void> {
  const moved = await moveScenarios(s, rows, dir);
  const next = (id: string): string => moved.get(id) ?? id;
  picked = picked.map(next);
  if (selected !== null) selected = next(selected);
  await refresh();
}

/** Runs a folder change, then reads again. */
async function inFolders(change: Promise<void>): Promise<void> {
  await change;
  await refresh();
}

/** Runs `rows`: one conversation each for one, one for all of them for several. */
const runRows = (rows: readonly ScenarioRow[]): Promise<number> => runScenarios(s, named(rows));

function openFindings(): void {
  form = null;
  showFindings = true;
  render();
}

/** Opens the form for `editing`, or a new scenario in folder `dir`. */
function openForm(editing: ScenarioRow | null, dir = ""): void {
  form = { form: makeForm(editing, draftOf(editing, dir)), id: ++formCount };
  render();
  scriptNames.read((names) => form?.form.setScripts(names));
}

/** A form holding `start`: a draft, or the form it replaces. Alone at the compact size, it leads back to the list when there is one. */
function makeForm(editing: ScenarioRow | null, start: ConstructorParameters<typeof ScenarioForm>[3]): ScenarioForm {
  const folders = withParents([...dirs, ...scenarios.map((x) => x.dir)]);
  const back = compact && scenarios.length > 0 ? { back: () => select(null) } : {};
  return new ScenarioForm(editing, s, { save: (input) => void save(input), cancel: () => { form = null; render(); }, ...back }, start, folders, scriptNames.names);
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
      picked = id === null ? [] : [id];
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

/** Deletes what the confirmation was about, one by one: each failure is told, the others still go. */
async function confirmDelete(): Promise<void> {
  const gone = deleting;
  deleting = [];
  render();
  const removed: ScenarioRow[] = [];
  for (const scenario of gone) {
    try {
      await call("deleteScenario", { id: scenario.id });
      removed.push(scenario);
    } catch (error) {
      fail(s.t("deleteFailed", { name: scenario.name, reason: reason(error) }), { id: TOAST.delete });
    }
  }
  const first = removed[0];
  if (!first) return;
  toast(removed.length === 1 ? s.t("deleted", { name: first.name }) : s.plural("deletedMany", removed.length), { id: TOAST.delete });
  picked = picked.filter((id) => !removed.some((x) => x.id === id));
  if (selected !== null && removed.some((x) => x.id === selected)) select(picked.at(-1) ?? null, true);
  await refresh();
}

const scenarioActions: ScenarioActions = {
  run: (scenario) => void runRows([scenario]),
  edit: (scenario) => openForm(scenario),
  askDelete: (scenario) => { deleting = [scenario]; render(); },
  confirmDelete: () => void confirmDelete(),
  cancelDelete: () => { deleting = []; render(); },
};

const menuActions: MenuActions = {
  run: (rows) => void runRows(rows),
  edit: (scenario) => openForm(scenario),
  move: (rows) => ask(movePrompt(s, rows, dirs, (dir) => void moveTo(rows, dir))),
  askDelete: (rows) => { deleting = [...rows]; render(); },
  close: () => { menu = null; render(); },
};

const folderActions: FolderActions = {
  newHere: (path) => openForm(null, path),
  newFolder: (path) => ask(newFolderPrompt(s, path, (made) => void inFolders(createFolder(s, made)))),
  rename: (path) => ask(renameFolderPrompt(s, path, (name) => void inFolders(renameFolder(s, path, name)))),
  remove: (path) => void inFolders(deleteFolder(s, path)),
  close: () => { menu = null; render(); },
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
  select: (key) => (isDirKey(key) ? toggleDir(dirOfKey(key), collapsed.has(dirOfKey(key))) : select(key)),
  pick,
  toggleDir,
  runDir: (path) => void runRows(underDir(shown(), path)),
  selectAll: () => pick(shown().map((x) => x.id)),
  menu: openMenu,
  run: (scenario) => void runRows([scenario]),
  newScenario: () => openForm(null),
  runAll: () => void runRows(shown()),
  fixAll: () => void fixFindings(s, fixable()),
  showFindings: () => openFindings(),
  setText: (text) => {
    filter = { ...filter, text };
    render();
  },
  toggleTag: (tag) => { filter = { ...filter, tags: toggled(filter.tags, tag) }; render(); },
  toggleTagsOpen: () => { filter = { ...filter, tagsOpen: !filter.tagsOpen }; render(); },
};

/** Ignores `finding` for `why`; answers whether the backend took it. Not ignored, the toast says why and the dialog stays. */
async function ignore(finding: Finding, why: string): Promise<boolean> {
  return write("ignore", { id: finding.id, reason: why }, finding, "ignoring", "ignored", "ignoreFailed", TOAST.ignore);
}

const write = (...args: Tail<Parameters<typeof writeFinding>>): Promise<boolean> => writeFinding(s, ...args);

// ---- drawing ---------------------------------------------------------------------------------

function render(): void {
  const layout = layoutOf({
    loaded, loadError, scenarioCount: scenarios.length, compact, formOpen: form !== null, centre: selected !== null || showFindings,
  });
  const key = JSON.stringify([layout.kind, s.locale, layout.kind === "split" ? layout.panes : layout.text]);
  if (key !== layoutKey) build(layout, key);
  const rows = shown();
  list?.update({
    rows, dirs, collapsed, total: scenarios.length, selected: marked(), tags: tagsOf(scenarios), chosenTags: filter.tags, tagsOpen: filter.tagsOpen,
    filterText: filter.text, problems, runCount: rows.length, fixCount: fixable().length,
    findingCount: applyFilters(findings, NO_FILTERS).length, findingsOpen: showFindings,
  });
  drawCentre();
  const gone = deleting;
  dialog?.set(gone.length > 0 ? `delete:${gone.map((x) => x.id).join(",")}` : "", () => (gone.length > 0 ? deleteDialog(s, gone, scenarioActions) : null));
  const open = menu;
  menuPlace?.set(open ? `menu:${open.id}` : "", () => {
    if (!open) return null;
    if (open.folder === null) return scenarioMenu(open.targets, open.at, menuActions, s);
    const path = open.folder;
    return folderMenu(path, isEmptyDir(path, scenarios, dirs), open.at, folderActions, s);
  });
  const asking = prompt;
  promptPlace?.set(asking ? `prompt:${asking.id}` : "", () => (asking ? promptDialog(s, asking.prompt, closePrompt, closePrompt) : null));
}

function closePrompt(): void {
  prompt = null;
  render();
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds. */
function build(layout: Layout, key: string): void {
  const hadRoot = layoutKey !== "";
  layoutKey = key;
  if (form) form = { form: makeForm(form.form.editing, form.form), id: ++formCount };
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  const menuNode = el("ui-stack", { gap: 0 }, []);
  menuPlace = new Place(menuNode);
  const promptNode = el("ui-stack", { gap: 0 }, []);
  promptPlace = new Place(promptNode);
  ignorePrompt = ignoreDialog(s, ignore);
  const tree = layout.kind === "split"
    ? splitTree(layout.panes, s, listHooks, filter.text, form?.form.node ?? null, () => select(null))
    : { ...NO_PLACES, body: layout.node(s, () => openForm(null), () => void refresh(true)) };
  ({ list, side, centre } = tree);
  // The body straight under the root: a `ui-scroll`, a column that holds one, or a `ui-splitter` fills the tab only there.
  send(
    ...(hadRoot ? [4, 3, 2, 1, 0].map((i) => remove(ROOT_ID, i)) : []),
    insert(ROOT_ID, 0, tree.body), insert(ROOT_ID, 1, dialogNode), insert(ROOT_ID, 2, ignorePrompt.node), insert(ROOT_ID, 3, menuNode), insert(ROOT_ID, 4, promptNode),
  );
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
  const open = form;
  // Side by side, the form is the region's own child, so only its fields scroll; anything else is in a scroll box.
  side?.set(open ? `form:${open.id}` : "centre", () => {
    const host = el("ui-stack", { gap: 0 }, []);
    centre = open ? null : new Place(host);
    return open ? open.form.node : el("ui-scroll", { label: s.t("title") }, [host]);
  });
  if (!centre) return;
  if (showFindings) {
    const sig = JSON.stringify(["findings", findings, [...filters.kinds], [...filters.severities], filters.state, filters.showIgnored, selectedFinding, runs]);
    centre.set(sig, findingsPane);
    return;
  }
  const several = pickedRows();
  if (several.length > 1) {
    centre.set(JSON.stringify(["selection", several.map((x) => [x.id, x.name])]), () => selectionPane(s, several, { run: (rows) => void runRows(rows), askDelete: menuActions.askDelete }));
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
// A run's agent may have ended its turn without end_run: the backend then answers that run stopped.
onViewEvent(CONVERSATIONS_CHANGED, () => (runGoingOn(scenarios, runs) ? refresh() : undefined));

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
