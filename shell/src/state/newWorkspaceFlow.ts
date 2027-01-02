// The New workspace dialog's steps (ui/workspace/NewWorkspaceDialog.tsx). 1, the form: a Name, an
// optional Folder and "Start with" (state/starters.ts); Create as before when no starter is ticked,
// else Continue. 2, before anything is created: what each ticked plugin asks for, from
// `plugin.details`, every item untickable; Create and add creates the workspace, then adds each
// plugin whose plan is the one shown (state/starterAdd.ts). 3, when any was not added: the
// workspace exists, each one not added says why, Retry adds those alone (a changed one is shown
// again first) and the workspace is never created twice.
//
// Each opening starts clean, or on the form as its kept draft left it (newWorkspaceFlowDraft.ts), and an answer that comes after the dialog was opened again changes
// nothing (`generation`). A starter refused because the server cannot answer yet (a dialog restored
// as the page starts) stays checking and is read again when the connection is up (`connected`); one
// that could not be checked is read again then, and when the Folder changes. Pressing the main button while the starters are still read waits for them,
// so a ticked one never skips step 2. Call inside a reactive owner (a component).

import type { PluginDetails } from "@bindings/PluginDetails";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceCreateField } from "@bindings/WorkspaceCreateField";
import { batch, createEffect, createMemo, createSignal, on, untrack } from "solid-js";
import { RpcFailure, codes } from "../api/rpc";
import { changeErrorText } from "./pluginAdmin";
import { defaultDeclined, toggled, type Declined } from "./requests";
import type { NewWorkspaceForm } from "./newWorkspaceFlowDraft";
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
  /** Whether the server can answer now (tracked); absent: always. Its return reads again what could not be read. */
  connected?: () => boolean;
}

export interface FlowView {
  /** Puts the focus in a field of step 1, shown again. */
  focusField: (field: WorkspaceCreateField) => void;
  /** Puts the focus on the heading of the step just shown. */
  focusStep: (step: Exclude<Step, "form">) => void;
  /** Closes the dialog and opens the workspace. */
  finish: (slug: string) => void;
}

/** The starters' ticks of a new opening. */
export const ALL_TICKED: Readonly<Record<StarterId, boolean>> = { dashboard: true, files: true, git: true, terminal: true };

export function createNewWorkspaceFlow(deps: FlowDeps, view: FlowView) {
  let generation = 0;
  const connected = deps.connected ?? (() => true);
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

  /**
   * A new opening: everything as new, or the form as `draft` kept it (newWorkspaceFlowDraft.ts),
   * the starters read again; what an earlier one still awaits is dropped.
   */
  const open = (draft: NewWorkspaceForm | null = null) => {
    generation += 1;
    const mine = generation;
    batch(() => {
      setStep("form");
      setPhase("idle");
      setName(draft?.name ?? "");
      setFolder(draft?.folder ?? "");
      clearErrors();
      setReads(loadingReads());
      setChoice(draft?.ticks ?? ALL_TICKED);
      setDeclined({});
      setCreated(null);
      setFailures([]);
      setAdding(null);
    });
    for (const id of STARTERS) readStarter(id, mine);
  };

  /** The starters refused because the server could not answer: "checking" until the connection is up. */
  const offline = new Set<StarterId>();
  /** Resolved once every starter has answered: what the main button waits for. */
  let waiters: (() => void)[] = [];
  const whenSettled = (): Promise<void> => (settled(untrack(reads)) ? Promise.resolve() : new Promise((resolve) => { waiters.push(resolve); }));
  const putRead = (id: StarterId, read: StarterRead) => {
    setReads((prev) => ({ ...prev, [id]: read }));
    if (!settled(untrack(reads))) return;
    const done = waiters;
    waiters = [];
    for (const resolve of done) resolve();
  };
  /**
   * Reads one starter for the opening `mine`. Refused because the server cannot answer yet (the
   * page is starting, the connection is lost), it stays "checking": the connection's return reads
   * it again (below). Never a final "could not be checked" for that.
   */
  function readStarter(id: StarterId, mine: number): void {
    offline.delete(id);
    putRead(id, { status: "loading" });
    deps.readDetails(id).then(
      (details): StarterRead | null => ({ status: "ready", details }),
      (e: unknown) => (e instanceof RpcFailure && e.code === codes.disconnected ? null : readFailure(e)),
    ).then((read) => {
      if (generation !== mine) return;
      // The person already waits on the main button: no waiting for the connection then.
      if (read === null && untrack(phase) === "checking") putRead(id, { status: "unreadable" });
      else if (read === null) offline.add(id);
      else putRead(id, read);
    }, () => undefined);
  }
  /** Reads again the starters `which` picks, for the opening on screen. */
  const readAgain = (which: (read: StarterRead) => boolean) => {
    if (generation === 0 || untrack(created) !== null) return;
    const now = untrack(reads);
    for (const id of STARTERS) if (which(now[id])) readStarter(id, generation);
  };
  // The connection back (or up at last, for a dialog restored as the page starts): what could not
  // be checked is checked.
  createEffect(on(connected, (up) => {
    if (up) readAgain((r) => r.status === "loading" || r.status === "unreadable");
  }, { defer: true }));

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
    // What still waits for the server. With none to answer, it could not be checked and is left out
    // (the connection's return checks it again); else it is asked again now, so the wait below ends.
    const waiting = [...offline];
    offline.clear();
    for (const id of waiting) {
      if (untrack(connected)) readStarter(id, mine);
      else putRead(id, { status: "unreadable" });
    }
    if (!settled(reads())) {
      setPhase("checking");
      await whenSettled();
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
    step, phase, busy, sending, name, folder, choice, nameError, folderError, error, rows, chosen, action, declined, created, failures, adding,
    open,
    setName: (text: string) => { setName(text); clearErrors(); },
    setFolder: (text: string) => {
      setFolder(text);
      clearErrors();
      // A starter that could not be checked is checked again with the folder changed.
      readAgain((r) => r.status === "unreadable");
    },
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
