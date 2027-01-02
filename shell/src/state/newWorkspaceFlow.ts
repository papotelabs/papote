// The New workspace dialog's steps (ui/workspace/NewWorkspaceDialog.tsx). 1, the form: a Name, an
// optional Folder and "Start with" (state/starters.ts); Create as before when no starter is ticked,
// else Continue. 2, before anything is created: what each ticked plugin asks for, from
// `plugin.details`, every item untickable; Create and add creates the workspace, then adds each
// plugin whose plan is the one shown (state/starterAdd.ts). 3, when any was not added: the
// workspace exists, each one not added says why, Retry adds those alone (a changed one is shown
// again first) and the workspace is never created twice.
//
// Each opening starts clean, and an answer that comes after the dialog was opened again changes
// nothing (`generation`). Pressing the main button while the starters are still read waits for them,
// so a ticked one never skips step 2. Call inside a reactive owner (a component).

import type { PluginDetails } from "@bindings/PluginDetails";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceCreateField } from "@bindings/WorkspaceCreateField";
import { batch, createMemo, createSignal } from "solid-js";
import { changeErrorText } from "./pluginAdmin";
import { defaultDeclined, toggled, type Declined } from "./requests";
import { addStarters, askedOf, type Asked, type StarterChoice, type StarterDeps, type StarterOutcome } from "./starterAdd";
import { STARTERS, chosenDetails, loadingReads, mainAction, readFailure, settled, starterRow, type StarterId, type StarterRead } from "./starters";
import { cleanName, submitCreate } from "./workspaceMenu";
import { wt } from "./workspaceStrings";

export type Step = "form" | "asks" | "result";
/** `checking`: the main button was pressed while the starters were still read. */
export type Phase = "idle" | "checking" | "creating" | "adding";

/** A starter that was not added, with the ask it was tried with. */
export interface Failure {
  asked: Asked;
  outcome: Exclude<StarterOutcome, { kind: "added" }>;
}

export interface FlowDeps {
  readDetails: (plugin: string) => Promise<PluginDetails>;
  create: (name: string, folder: string | null) => Promise<Workspace>;
  /** A failed creation in words (messageOf). */
  explain: (error: unknown) => string;
  planAdd: StarterDeps["planAdd"];
  addPlugin: StarterDeps["addPlugin"];
}

export interface FlowView {
  /** Puts the focus in a field of step 1, shown again. */
  focusField: (field: WorkspaceCreateField) => void;
  /** Puts the focus on the heading of the step just shown. */
  focusStep: (step: Exclude<Step, "form">) => void;
  /** Closes the dialog and opens the workspace. */
  finish: (slug: string) => void;
}

const ALL_TICKED: Record<StarterId, boolean> = { dashboard: true, files: true, git: true, terminal: true };

export function createNewWorkspaceFlow(deps: FlowDeps, view: FlowView) {
  let generation = 0;
  let readsDone: Promise<unknown> = Promise.resolve();
  const [step, setStep] = createSignal<Step>("form");
  const [phase, setPhase] = createSignal<Phase>("idle");
  const [name, setName] = createSignal("");
  const [folder, setFolder] = createSignal("");
  /** What is wrong with the Name (the dialog's own check, or the server's), said under it. */
  const [nameError, setNameError] = createSignal<string | null>(null);
  /** The server's refusal of the Folder, said under it. */
  const [folderError, setFolderError] = createSignal<string | null>(null);
  /** The server's refusal of no field in particular, which Investigate can look into. */
  const [error, setError] = createSignal<string | null>(null);
  const [reads, setReads] = createSignal<Record<StarterId, StarterRead>>(loadingReads());
  /** The person's ticks, kept while a row is off. */
  const [choice, setChoice] = createSignal<Record<StarterId, boolean>>(ALL_TICKED);
  /** The requested items left unticked, by plugin: the optional ones at first. */
  const [declined, setDeclined] = createSignal<Declined>({});
  const [created, setCreated] = createSignal<Workspace | null>(null);
  const [failures, setFailures] = createSignal<Failure[]>([]);
  /** The plugin being added, for the line that says so. */
  const [adding, setAdding] = createSignal<string | null>(null);

  const rows = createMemo(() => STARTERS.map((id) => starterRow(id, reads()[id], choice()[id], folder().trim() !== "")));
  const chosen = createMemo(() => chosenDetails(rows(), reads()).map(askedOf));
  const action = () => mainAction(rows());
  const busy = () => phase() !== "idle";
  /**
   * Creating or adding: what is ticked was taken when the button was pressed, so a tick now would
   * look taken and not be. The boxes are disabled and a tick is ignored. While the starters are
   * still checked nothing was taken yet: a tick then counts.
   */
  const sending = () => phase() === "creating" || phase() === "adding";

  const clearErrors = () => {
    setNameError(null);
    setFolderError(null);
    setError(null);
  };

  /** A new opening: everything as new, the starters read again; what an earlier one still awaits is dropped. */
  const open = () => {
    generation += 1;
    const mine = generation;
    batch(() => {
      setStep("form");
      setPhase("idle");
      setName("");
      setFolder("");
      clearErrors();
      setReads(loadingReads());
      setChoice(ALL_TICKED);
      setDeclined({});
      setCreated(null);
      setFailures([]);
      setAdding(null);
    });
    readsDone = Promise.all(STARTERS.map((id) => deps.readDetails(id).then(
      (details): StarterRead => ({ status: "ready", details }),
      (e: unknown) => readFailure(e),
    ).then((read) => { if (generation === mine) setReads((prev) => ({ ...prev, [id]: read })); })));
  };

  /** Says `message` under `field`, back on step 1, which takes the focus to be corrected. */
  const fieldRefused = (field: WorkspaceCreateField, message: string) => {
    clearErrors();
    setStep("form");
    if (field === "name") setNameError(message);
    else setFolderError(message);
    view.focusField(field);
  };

  /** `workspace.create`; answers the workspace, or null once its refusal is said. */
  const createIt = async (mine: number): Promise<Workspace | null> => {
    setPhase("creating");
    const outcome = await submitCreate(name(), folder(), deps.create, deps.explain);
    if (generation !== mine) return null;
    setPhase("idle");
    if (outcome.kind === "invalid") fieldRefused("name", outcome.error);
    else if (outcome.kind === "refused") fieldRefused(outcome.field, outcome.error);
    else if (outcome.kind === "failed") {
      clearErrors();
      setError(outcome.error);
    } else return outcome.value;
    return null;
  };

  const starterDeps = (ws: Workspace): StarterDeps => ({
    planAdd: deps.planAdd,
    addPlugin: deps.addPlugin,
    explain: (e, plugin, act) => changeErrorText(e, { action: act, plugin: plugin.id, workspaceName: ws.name, nameOf: (id) => (id === plugin.id ? plugin.name : id) }),
  });

  /** Adds `choices` to `ws` in turn; all added opens it, else step 3 says what was not. */
  const addAll = async (ws: Workspace, choices: StarterChoice[], mine: number) => {
    setPhase("adding");
    const outcomes = await addStarters(ws.slug, choices, starterDeps(ws), (p) => { if (generation === mine) setAdding(p.name); });
    if (generation !== mine) return;
    const failed: Failure[] = [];
    const next = { ...declined() };
    for (const c of choices) {
      const outcome = outcomes[c.asked.id];
      if (outcome === undefined || outcome.kind === "added") continue;
      failed.push({ asked: c.asked, outcome });
      // A new ask starts as any add card does: its optional items unticked.
      if (outcome.kind === "changed") next[c.asked.id] = defaultDeclined(outcome.asked.requests);
    }
    batch(() => {
      setPhase("idle");
      setAdding(null);
      setDeclined(next);
      setFailures(failed);
    });
    if (failed.length === 0) {
      view.finish(ws.slug);
      return;
    }
    setStep("result");
    view.focusStep("result");
  };

  /** Step 1's main button: Create as before, or on to step 2. */
  const submitForm = async () => {
    if (busy()) return;
    const mine = generation;
    if (!settled(reads())) {
      setPhase("checking");
      await readsDone;
      if (generation !== mine) return;
      setPhase("idle");
    }
    if (action() === "create") {
      const ws = await createIt(mine);
      if (ws !== null) view.finish(ws.slug);
      return;
    }
    if (cleanName(name()) === null) {
      fieldRefused("name", wt("name.empty"));
      return;
    }
    const start = { ...declined() };
    for (const a of chosen()) start[a.id] ??= defaultDeclined(a.requests);
    batch(() => {
      clearErrors();
      setDeclined(start);
      setStep("asks");
    });
    view.focusStep("asks");
  };

  /** Step 2's Create and add. */
  const createAndAdd = async () => {
    if (busy() || created() !== null) return;
    const mine = generation;
    const choices = chosen().map((asked) => ({ asked, declined: declined()[asked.id] ?? [] }));
    clearErrors();
    const ws = await createIt(mine);
    if (ws === null) return;
    setCreated(ws);
    await addAll(ws, choices, mine);
  };

  /** Step 3's Retry: the ones not added alone, a changed one with the ask now shown. */
  const retry = async () => {
    const ws = created();
    if (busy() || ws === null) return;
    const choices = failures().map((f) => {
      const asked = f.outcome.kind === "changed" ? f.outcome.asked : f.asked;
      return { asked, declined: declined()[asked.id] ?? [] };
    });
    await addAll(ws, choices, generation);
  };

  /** Back to step 1, with everything typed and ticked. */
  const back = () => {
    if (busy()) return;
    clearErrors();
    setStep("form");
    view.focusField("name");
  };

  /**
   * Escape, the ✕ or Cancel: nothing while it creates or adds; once the workspace exists, it opens.
   * While the starters are still read nothing was sent: it closes, and that press creates nothing.
   */
  const requestClose = (close: () => void) => {
    if (phase() === "checking") {
      generation += 1;
      setPhase("idle");
    }
    if (busy()) return;
    const ws = created();
    if (ws === null) close();
    else view.finish(ws.slug);
  };

  return {
    step, phase, busy, sending, name, folder, nameError, folderError, error, rows, chosen, action, declined, created, failures, adding,
    open,
    setName: (text: string) => { setName(text); clearErrors(); },
    setFolder: (text: string) => { setFolder(text); clearErrors(); },
    tick: (id: StarterId, on: boolean) => {
      if (sending()) return;
      setChoice({ ...choice(), [id]: on });
    },
    toggleItem: (plugin: string, item: string, ticked: boolean) => {
      if (sending()) return;
      setDeclined({ ...declined(), [plugin]: toggled(declined()[plugin] ?? [], item, ticked) });
    },
    submitForm, createAndAdd, retry, back, requestClose,
  };
}

export type NewWorkspaceFlow = ReturnType<typeof createNewWorkspaceFlow>;
