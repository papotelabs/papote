// The add form of Settings › MCP servers (wiki: External MCP servers › The settings page, "Add a
// server"; mockup mcp-links/add.html): its fields, the last Test's outcome, the tools ticked and
// the workspaces to turn it on in. **Add** is offered only after a Test that connected with the
// fields as they are now: any change to a field sends the form back to "not tested". OAuth is the
// exception: it has no token to test with, so Add saves it at once with no tool, needing sign-in. A Test that
// meets a local address asks for the confirmation, which sets `localAddress` for the next Test.
// The secret is never in this store: the caller reads it from its field for each call. A kept
// draft may give the fields it starts from (ui/settings/mcp/mcpKept.ts), never a Test's outcome.
// The name, the ID and the address are checked here first (mcpDraftCheck.ts), on Test, on Add and
// on leaving a field that was edited: every problem shows at its field at once, and nothing is
// sent while there is one. What the server still refuses shows at its field as before.

import type { DraftTest } from "@bindings/DraftTest";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { LocalAddress } from "@bindings/LocalAddress";
import type { McpLinkView } from "@bindings/McpLinkView";
import { createStore, produce } from "solid-js/store";
import { CHECKED_FIELDS, draftProblems, fieldProblem, firstProblem, isChecked, type CheckedField, type DraftProblem } from "./mcpDraftCheck";
import { EMPTY_FIELDS, draftOf, fieldOfInvalid, mcpRefusalOf, suggestId, type DraftField, type DraftFields } from "./mcpLinkRules";

export type Connected = Extract<DraftTest, { outcome: "connected" }>;

/** What the last Test found, or that none ran since the fields changed. */
export type TestState =
  | { kind: "idle" }
  | { kind: "testing" }
  | { kind: "connected"; result: Connected }
  | { kind: "needsSignIn"; reason: string }
  | { kind: "failed"; reason: string }
  | { kind: "confirm"; local: LocalAddress };

export interface AddFlowState {
  fields: DraftFields;
  /** Whether the id still follows the name (until the person types one). */
  idFollowsName: boolean;
  test: TestState;
  /** The tools of the connected Test, by the name Papote offers, ticked or not. */
  ticked: Record<string, boolean>;
  /** The workspaces to turn it on in, by slug. */
  workspaces: string[];
  /** A message by the field it is about; `form` for one that names none. */
  errors: Partial<Record<DraftField | "form", string>>;
  /** The checked fields typed in since their last check: leaving one checks it. */
  edited: Partial<Record<CheckedField, boolean>>;
  busy: "test" | "add" | null;
}

export interface AddFlowDeps {
  test: (draft: LinkDraft) => Promise<DraftTest>;
  add: (draft: LinkDraft, tools: readonly string[], workspace: string | null) => Promise<McpLinkView>;
  enable: (workspace: string, link: string, on: boolean) => Promise<McpLinkView>;
  /** A locked secret store: the caller opens the unlock prompt. Answers whether the error was that. */
  locked: (error: unknown) => boolean;
  messageOf: (error: unknown) => string;
  /** The ids of the links already saved: a new one may not take theirs. */
  taken: () => readonly string[];
  /** A problem of mcpDraftCheck.ts in words, for the field it is shown at. */
  problemText: (problem: DraftProblem, fields: DraftFields) => string;
}

/** The test outcome as the form keeps it. */
export function testStateOf(found: DraftTest): TestState {
  switch (found.outcome) {
    case "connected": return { kind: "connected", result: found };
    case "needsSignIn": return { kind: "needsSignIn", reason: found.reason };
    case "failed": return { kind: "failed", reason: found.reason };
    case "needsConfirmation": return { kind: "confirm", local: found.local };
  }
}

type Errors = AddFlowState["errors"];

/** `errors` without the messages of `keys`. */
function withoutErrors(errors: Errors, ...keys: string[]): Errors {
  const kept: Errors = {};
  for (const [k, v] of Object.entries(errors)) {
    const field = ERROR_KEYS.find((e) => e === k);
    if (field !== undefined && !keys.includes(k)) kept[field] = v;
  }
  return kept;
}
const ERROR_KEYS = ["id", "name", "url", "headerName", "clientId", "secret", "timeout", "form"] as const;

/** The form a kept draft starts from: its fields (no local address: that is confirmed again) and whether the id follows the name. */
export interface AddFlowStart {
  fields: DraftFields;
  idFollowsName: boolean;
}

export function createMcpAddFlow(deps: AddFlowDeps, workspace: string | null, start?: AddFlowStart) {
  const [state, setState] = createStore<AddFlowState>({
    fields: { ...(start?.fields ?? EMPTY_FIELDS), localAddress: null },
    idFollowsName: start?.idFollowsName ?? true,
    test: { kind: "idle" },
    ticked: {},
    workspaces: workspace === null ? [] : [workspace],
    errors: {},
    edited: {},
    busy: null,
  });

  /** A field changed: the last Test no longer speaks for the form. */
  function setField<K extends keyof DraftFields>(key: K, value: DraftFields[K]): void {
    setState(produce((s) => {
      s.fields[key] = value;
      const followed = key === "name" && s.idFollowsName;
      if (followed) s.fields.id = suggestId(String(value));
      if (key === "id") s.idFollowsName = false;
      // A new address is not the one confirmed.
      if (key === "url") s.fields.localAddress = null;
      // Ticking the confirmation keeps it shown until the next Test; any other change, but during
      // a Test, sends the form back to "not tested".
      if (key !== "localAddress" && s.test.kind !== "testing") s.test = { kind: "idle" };
      if (isChecked(key)) s.edited[key] = true;
      // What was said of the field (and of the id that follows the name) was said of another text.
      s.errors = withoutErrors(s.errors, key, "form", ...(followed ? ["id"] : []));
    }));
  }

  /** The person left a field: one typed in since its last check says what is wrong with it, at once. */
  function leaveField(key: keyof DraftFields): void {
    if (!isChecked(key) || state.edited[key] !== true) return;
    const problem = fieldProblem(key, state.fields, deps.taken());
    setState(produce((s) => {
      s.edited[key] = false;
      s.errors = withoutErrors(s.errors, key);
      if (problem !== null) s.errors[key] = deps.problemText(problem, s.fields);
    }));
  }

  /**
   * Checks the name, the ID and the address as typed and shows every problem at its field. Answers
   * the first field with one, for the caller to focus; null when all pass. Test and Add send
   * nothing while it answers a field.
   */
  function check(): CheckedField | null {
    const found = draftProblems(state.fields, deps.taken());
    setState(produce((s) => {
      s.edited = {};
      s.errors = withoutErrors(s.errors, ...CHECKED_FIELDS);
      for (const field of CHECKED_FIELDS) {
        const problem = found[field];
        if (problem !== undefined) s.errors[field] = deps.problemText(problem, s.fields);
      }
    }));
    return firstProblem(found);
  }

  /** The secret was typed again: the last Test was made with another. */
  function secretChanged(): void {
    setState(produce((s) => {
      if (s.test.kind === "connected" || s.test.kind === "failed" || s.test.kind === "needsSignIn") s.test = { kind: "idle" };
      s.errors = withoutErrors(s.errors, "secret");
    }));
  }

  /** The person ticked (or unticked) *Connect to … on this computer or my network*. */
  function confirmLocal(on: boolean): void {
    if (state.test.kind !== "confirm") return;
    setField("localAddress", on ? state.test.local.address : null);
  }

  /** Puts a failure by its field, or above the buttons. */
  function fail(error: unknown): void {
    if (deps.locked(error)) {
      setState("errors", "form", deps.messageOf(error));
      return;
    }
    const refusal = mcpRefusalOf(error);
    if (refusal?.reason === "needs-confirmation") {
      setState("test", { kind: "confirm", local: refusal.local });
      return;
    }
    const field = fieldOfInvalid(error);
    setState("errors", field ?? "form", deps.messageOf(error));
  }

  async function test(secret: string): Promise<void> {
    // An OAuth draft has no token to test with: it is saved, then signed in from its page.
    if (state.busy !== null || state.fields.auth === "oauth" || check() !== null) return;
    setState(produce((s) => { s.busy = "test"; s.errors = {}; s.test = { kind: "testing" }; }));
    try {
      const found = await deps.test(draftOf(state.fields, secret));
      const next = testStateOf(found);
      setState(produce((s) => {
        s.test = next;
        // Every tool comes back off: the form shows them all on, for the person to untick.
        s.ticked = next.kind === "connected" ? Object.fromEntries(next.result.tools.map((t) => [t.name, true])) : {};
      }));
    } catch (error) {
      setState("test", { kind: "idle" });
      fail(error);
    } finally {
      setState("busy", null);
    }
  }

  function tick(tool: string, on: boolean): void {
    setState("ticked", tool, on);
  }

  function pickWorkspace(slug: string, on: boolean): void {
    setState("workspaces", (list) => (on ? [...list.filter((w) => w !== slug), slug] : list.filter((w) => w !== slug)));
  }

  /** Whether this draft is added without a Test: OAuth, whose sign-in belongs to a saved link. */
  const addsUntested = () => state.fields.auth === "oauth";

  /** Whether Add may be pressed: a Test connected with the fields as they are, or an OAuth draft. */
  const canAdd = () => (addsUntested() || state.test.kind === "connected") && state.busy === null;

  /** Saves it, turns it on where ticked; answers the link, or null when it failed (the error is shown). */
  async function add(secret: string): Promise<McpLinkView | null> {
    if (!canAdd() || check() !== null) return null;
    // OAuth: saved needing sign-in, with no tool; they are read once the person signs in.
    const tested = state.test.kind === "connected" && !addsUntested() ? state.test.result.tools : [];
    const tools = tested.map((t) => t.name).filter((name) => state.ticked[name] === true);
    const [first, ...rest] = state.workspaces;
    setState(produce((s) => { s.busy = "add"; s.errors = {}; }));
    try {
      let link = await deps.add(draftOf(state.fields, secret), tools, first ?? null);
      for (const ws of rest) link = await deps.enable(ws, link.id, true);
      return link;
    } catch (error) {
      fail(error);
      return null;
    } finally {
      setState("busy", null);
    }
  }

  return { state, setField, leaveField, check, secretChanged, confirmLocal, test, tick, pickWorkspace, addsUntested, canAdd, add };
}

export type McpAddFlow = ReturnType<typeof createMcpAddFlow>;
