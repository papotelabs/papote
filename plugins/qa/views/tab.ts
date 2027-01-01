// The QA tab: a scenario runner modelled on the Runner's. On the left (scenarioList.ts) the header
// (New scenario, Run all, Fix all), a filter and the scenarios, each with its last result and a Run
// button; in the centre the selected scenario with its results and their findings
// (scenarioDetail.ts), the form of New scenario and Edit (formPart.ts), or the findings of every
// run (findingsPart.ts). At the compact size the list and the centre take turns. Run starts
// the QA agent in a conversation of its own (runScenarios.ts); Fix and Fix all start fix
// conversations (fixRun.ts). The backend sends `changed` after each change: the tab reads again.
// What fails (a read, a save, an ignore) is told in a toast or inline in the form, never drawn
// elsewhere (failures.ts). What is shown is in the address; the choices and drafts are kept
// (keptUi.ts), read before the first draw. Bundled into dist/views/tab.js by `pnpm build`.

import { ROOT_ID, ReadTeller, call, el, insert, onContext, onEnvironmentChange, onInit, onViewEvent, reason, remove, send } from "@papote/plugin/view";
import { CHANGED, type Finding, type RunRow, type ScenarioRow } from "../shared/types.ts";
import { TOAST, again } from "./failures.ts";
import { FindingsPart } from "./findingsPart.ts";
import { fixFindings } from "./fixRun.ts";
import { writeFinding } from "./findingWrite.ts";
import { FormPart } from "./formPart.ts";
import { ignoreDialog, type IgnoreDialog } from "./ignoreDialog.ts";
import { AddressKeeper, KEPT_MAX, addressOf, keepIn, keptCollapsed, keptFilterText, keptPicked, keptTags, loadKept, type Address } from "./keptUi.ts";
import { NO_PLACES, layoutOf, splitTree, type Layout } from "./layout.ts";
import { CONVERSATIONS_CHANGED, NO_FILTERS, NO_SCENARIO_FILTER, applyFilters, filterScenarios, readRuns, runGoingOn, tagsOf, toggled, type ScenarioFilter } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { readAll } from "./reading.ts";
import { runScenarios } from "./runScenarios.ts";
import { deleteDialog, scenarioDetail, selectionPane, type ScenarioActions } from "./scenarioDetail.ts";
import { deleteFolder, deleteScenarios } from "./folderOps.ts";
import { PromptPart } from "./promptPart.ts";
import type { ListHooks, ScenarioList } from "./scenarioList.ts";
import { folderMenu, scenarioMenu, type FolderActions, type MenuActions } from "./scenarioMenu.ts";
import { strings, type Strings } from "./strings.ts";
import { dirOfKey, idsOfKeys, isDirKey, isEmptyDir, underDir, withParents } from "./tree.ts";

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
/** What the Delete confirmation is about: one scenario, or the selection. */
let deleting: ScenarioRow[] = [];
/** Every scenario selected in the list (`selected` is the last of them, which the centre shows). */
let picked: string[] = [];
/** The right-click menu open: what it acts on (scenarios, or the folder `folder`, "" below the rows) and where. */
let menu: { targets: ScenarioRow[]; folder: string | null; at: { x: number; y: number }; id: number } | null = null;
/** Every folder that exists, and the ones the person closed. */
let dirs: string[] = [];
let collapsed = new Set<string>();
let openCount = 0; // numbers each menu opened, so each draws anew
let readSeq = 0;
const loadRead = new ReadTeller(TOAST.load);
/** The kept values were read: from then on, each choice is kept. */
let ready = false;
const address = new AddressKeeper();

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
/** Every folder, with those the scenarios are in. */
const knownDirs = (): string[] => withParents([...dirs, ...scenarios.map((x) => x.dir)]);

const part = new FindingsPart({
  strings: () => s,
  findings: () => findings,
  runs: () => runs,
  askIgnore: (finding) => ignorePrompt?.open(finding),
  changed: (shownNow) => {
    if (shownNow) address.moved();
    render();
  },
});

const forms = new FormPart({
  strings: () => s,
  compact: () => compact,
  scenarios: () => scenarios,
  folders: knownDirs,
  back: () => select(null),
  saved: async (id, closed) => {
    if (closed) {
      showFindings = false;
      if (id !== selected) runs = [];
      selected = id;
      picked = id === null ? [] : [id];
    }
    render();
    await refresh();
  },
  render: () => render(),
});

/** The one-field dialog (move, new folder, rename). */
const prompts = new PromptPart({
  strings: () => s,
  scenarios: () => scenarios,
  dirs: () => dirs,
  folders: knownDirs,
  moved: (ids) => {
    // The selection follows the scenarios moved to their new ids.
    const next = (id: string): string => ids.get(id) ?? id;
    picked = picked.map(next);
    if (selected !== null) selected = next(selected);
  },
  refresh: () => refresh(),
  render: () => render(),
});

// ---- reading -------------------------------------------------------------------------------

/** The scenario the centre shows after a read: the selected one when it is still there, else (at a regular width) the first. */
function chosen(list: readonly ScenarioRow[]): string | null {
  if (selected !== null && list.some((x) => x.id === selected)) return selected;
  return !compact && !showFindings && forms.open === null ? (list[0]?.id ?? null) : null;
}

/** Reads, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  const seq = ++readSeq;
  const answer = await readAll(s, chosen);
  if (seq !== readSeq) return;
  loadRead.end(typeof answer === "string" ? answer : null, asked, again(s, () => void refresh(true)));
  if (typeof answer === "string") {
    // What was read before stays; with nothing, the page says it is not loaded.
    loadError = loaded ? null : answer;
    if (loadError !== null) render();
    return;
  }
  const first = !loaded;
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
  forgetGone();
  // The form and the one-field dialog left open come back with what was typed, unless what they are about is gone.
  if (first) {
    forms.restore();
    prompts.restore();
  }
  render();
}

/** What is kept that names something gone (a finding, a folder, a tag, the scenario edited) is forgotten. */
function forgetGone(): void {
  part.forgetGone();
  forms.forgetGone();
  const known = new Set(knownDirs());
  collapsed = new Set([...collapsed].filter((d) => known.has(d)));
  const tags = tagsOf(scenarios);
  filter = { ...filter, tags: new Set([...filter.tags].filter((t) => tags.includes(t))) };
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
  forms.close();
  showFindings = false;
  address.moved();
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

/** Runs `rows`: one conversation each for one, one for all of them for several. */
const runRows = (rows: readonly ScenarioRow[]): Promise<number> => runScenarios(s, named(rows));

function openFindings(): void {
  forms.close();
  showFindings = true;
  address.moved();
  render();
}

/** Deletes what the confirmation was about, one by one: each failure is told, the others still go. */
async function confirmDelete(): Promise<void> {
  const gone = deleting;
  deleting = [];
  render();
  const removed = await deleteScenarios(s, gone);
  if (removed.length === 0) return;
  picked = picked.filter((id) => !removed.some((x) => x.id === id));
  if (selected !== null && removed.some((x) => x.id === selected)) select(picked.at(-1) ?? null, true);
  await refresh();
}

const scenarioActions: ScenarioActions = {
  run: (scenario) => void runRows([scenario]),
  edit: (scenario) => forms.openFor(scenario),
  askDelete: (scenario) => { deleting = [scenario]; render(); },
  confirmDelete: () => void confirmDelete(),
  cancelDelete: () => { deleting = []; render(); },
};

const menuActions: MenuActions = {
  run: (rows) => void runRows(rows),
  edit: (scenario) => forms.openFor(scenario),
  move: (rows) => prompts.ask({ kind: "move", ids: rows.map((x) => x.id) }),
  askDelete: (rows) => { deleting = [...rows]; render(); },
  close: () => { menu = null; render(); },
};

const folderActions: FolderActions = {
  newHere: (path) => forms.openFor(null, path),
  newFolder: (path) => prompts.ask({ kind: "newFolder", parent: path }),
  rename: (path) => prompts.ask({ kind: "rename", path }),
  remove: (path) => void deleteFolder(s, path).then(() => refresh()),
  close: () => { menu = null; render(); },
};

const listHooks: ListHooks = {
  select: (key) => (isDirKey(key) ? toggleDir(dirOfKey(key), collapsed.has(dirOfKey(key))) : select(key)),
  pick,
  toggleDir,
  runDir: (path) => void runRows(underDir(shown(), path)),
  selectAll: () => pick(shown().map((x) => x.id)),
  menu: openMenu,
  run: (scenario) => void runRows([scenario]),
  newScenario: () => forms.openFor(null),
  runAll: () => void runRows(shown()),
  fixAll: () => void fixFindings(s, part.fixable()),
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
  return writeFinding(s, "ignore", { id: finding.id, reason: why }, finding, "ignoring", "ignored", "ignoreFailed", TOAST.ignore);
}

// ---- what is kept ------------------------------------------------------------------------------

/** Takes what address `a` shows, before anything is read (its scenario is checked by the read). No scenario named: the last of the kept selection. */
function takeAddress(a: Address): void {
  address.heard(a);
  showFindings = a.findings;
  part.selected = a.finding;
  selected = a.findings ? null : (a.scenario ?? picked.at(-1) ?? null);
  if (selected !== null && !picked.includes(selected)) picked = [selected];
}

/** The address moved (Back, a link): the tab shows what it names. Its own address heard back changes nothing. */
function heardAddress(a: Address): void {
  if (!loaded) takeAddress(a);
  else if (!address.heard(a)) return;
  else if (a.findings) {
    part.selected = a.finding;
    openFindings();
  } else select(a.scenario, a.scenario !== null && picked.includes(a.scenario));
}

/** Keeps the choices once they were read, and sends what is shown to the address once the scenarios were. */
function keepNow(): void {
  if (!ready) return;
  keepIn(keptPicked, picked.slice(-KEPT_MAX));
  keepIn(keptCollapsed, [...collapsed].slice(-KEPT_MAX));
  keepIn(keptFilterText, filter.text);
  keepIn(keptTags, { tags: [...filter.tags], open: filter.tagsOpen });
  if (loaded) address.send({ scenario: showFindings ? null : selected, findings: showFindings, finding: showFindings ? part.selected : null });
}

// ---- drawing ---------------------------------------------------------------------------------

function render(): void {
  const form = forms.open;
  const layout = layoutOf({
    loaded, loadError, scenarioCount: scenarios.length, compact, formOpen: form !== null, centre: selected !== null || showFindings,
  });
  const key = JSON.stringify([layout.kind, s.locale, layout.kind === "split" ? layout.panes : layout.text]);
  if (key !== layoutKey) build(layout, key);
  const rows = shown();
  list?.update({
    rows, dirs, collapsed, total: scenarios.length, selected: marked(), tags: tagsOf(scenarios), chosenTags: filter.tags, tagsOpen: filter.tagsOpen,
    filterText: filter.text, problems, runCount: rows.length, fixCount: part.fixable().length,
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
  const asking = prompts.drawn();
  promptPlace?.set(asking.key, asking.node);
  keepNow();
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds; the Ignore dialog opens again with the reason typed. */
function build(layout: Layout, key: string): void {
  const hadRoot = layoutKey !== "";
  layoutKey = key;
  forms.rebuild();
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  const menuNode = el("ui-stack", { gap: 0 }, []);
  menuPlace = new Place(menuNode);
  const promptNode = el("ui-stack", { gap: 0 }, []);
  promptPlace = new Place(promptNode);
  ignorePrompt = ignoreDialog(s, ignore);
  const tree = layout.kind === "split"
    ? splitTree(layout.panes, s, listHooks, filter.text, forms.open?.form.node ?? null, () => select(null))
    : { ...NO_PLACES, body: layout.node(s, () => forms.openFor(null), () => void refresh(true)) };
  ({ list, side, centre } = tree);
  // The body straight under the root: a `ui-scroll`, a column that holds one, or a `ui-splitter` fills the tab only there.
  send(
    ...(hadRoot ? [4, 3, 2, 1, 0].map((i) => remove(ROOT_ID, i)) : []),
    insert(ROOT_ID, 0, tree.body), insert(ROOT_ID, 1, dialogNode), insert(ROOT_ID, 2, ignorePrompt.node), insert(ROOT_ID, 3, menuNode), insert(ROOT_ID, 4, promptNode),
  );
  if (loaded) ignorePrompt.restore(findings);
}

/** Draws what the centre shows: the form, the findings, the selected scenario, or a hint. */
function drawCentre(): void {
  const open = forms.open;
  // Side by side, the form is the region's own child, so only its fields scroll; anything else is in a scroll box.
  side?.set(open ? `form:${open.id}` : "centre", () => {
    const host = el("ui-stack", { gap: 0 }, []);
    centre = open ? null : new Place(host);
    return open ? open.form.node : el("ui-scroll", { label: s.t("title"), keep: "centre" }, [host]);
  });
  if (!centre) return;
  if (showFindings) {
    centre.set(part.sig(), () => part.pane());
    return;
  }
  const several = pickedRows();
  if (several.length > 1) {
    centre.set(JSON.stringify(["selection", several.map((x) => [x.id, x.name])]), () => selectionPane(s, several, { run: (rows) => void runRows(rows), askDelete: menuActions.askDelete }));
    return;
  }
  const scenario = current();
  if (scenario) {
    centre.set(JSON.stringify(["scenario", scenario, runs, findings]), () => scenarioDetail(s, scenario, runs, findings, { ...scenarioActions, ...part.actions }));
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

onContext((context) => heardAddress(addressOf(context)));

onInit(async (context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  // What was kept comes back before the first draw.
  await loadKept();
  picked = [...keptPicked.get()];
  collapsed = new Set(keptCollapsed.get());
  const tags = keptTags.get();
  filter = { text: keptFilterText.get(), tags: new Set(tags.tags), tagsOpen: tags.open };
  part.reload();
  takeAddress(addressOf(context));
  ready = true;
  render();
  await refresh();
});
