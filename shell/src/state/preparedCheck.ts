// The editor's live template check (wiki: Prepared conversations › Screens › 3b): the core's
// `prepared.check` renders the draft with sample values; the shell parses no template. Asked a
// moment after the last change; an answer to an older draft, or to another workspace, is dropped,
// so a late answer never replaces a newer one. A failure whose real fix is closing a block at the
// end (`{% endif %}`) offers it, once the core checked the fixed text too. A check that could not
// run (server unreachable) is told apart from a template error, with a retry.

import type { PresetChange } from "@bindings/PresetChange";
import type { PlaceNeeds } from "@bindings/PlaceNeeds";
import type { PresetId } from "@bindings/PresetId";
import { createEffect, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import type { TemplateUses } from "@bindings/TemplateUses";
import type { PreparedCheckParams, PreparedCheckResult } from "../api/preparedWire";
import { closingCandidates } from "./preparedInsert";

/** How long the check waits after the last change. */
export const CHECK_DELAY_MS = 300;

export type CheckState =
  /** Nothing to check: the form has a fault the shell tells (an empty template, a bad input). */
  | { status: "idle" }
  | { status: "checking"; key: string }
  | { status: "valid"; key: string; uses: TemplateUses; needsDialog: boolean; needs: PlaceNeeds[] }
  /** `fix`: the tag that closes what is open, once the core found the text valid with it at the end. */
  | { status: "failed"; key: string; line?: number; message: string; fix: string | null }
  /** The check could not run: not a template error. */
  | { status: "unreachable"; key: string; message: string };

export interface TemplateCheckOptions {
  workspace: Accessor<string>;
  /** What the check depends on (preparedForm.ts `checkKey`); null when the form cannot be checked now. */
  key: Accessor<string | null>;
  /** The draft to check, read when the check runs. */
  draft: () => PresetChange;
  /** The preset edited; undefined for a new one. */
  preset: () => PresetId | undefined;
  request: (params: PreparedCheckParams) => Promise<PreparedCheckResult>;
  delayMs?: number;
}

export interface TemplateCheck {
  /** The last answer, or `checking` while the current draft's is awaited. */
  state: Accessor<CheckState>;
  /** The current draft's answer when it is valid; null otherwise (Save and Test start stay off). */
  valid: Accessor<Extract<CheckState, { status: "valid" }> | null>;
  /** Asks again now (after "could not be checked"). */
  retry: () => void;
}

const errorText = (err: unknown): string => (err instanceof Error ? err.message : String(err));

export function createTemplateCheck(o: TemplateCheckOptions): TemplateCheck {
  const [state, setState] = createSignal<CheckState>({ status: "idle" });
  let asked = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    asked += 1;
  };

  /** The fix offered for a failed text: the first closing tag with which the core finds it valid. */
  const fixOf = async (params: PreparedCheckParams, mine: number): Promise<string | null> => {
    for (const tag of closingCandidates(params.draft.prompt ?? "")) {
      const fixed = await o.request({ ...params, draft: { ...params.draft, prompt: `${params.draft.prompt ?? ""}${tag}` } }).catch(() => null);
      if (mine !== asked) return null;
      if (fixed?.status === "valid") return tag;
    }
    return null;
  };

  const run = async (mine: number, workspace: string, key: string) => {
    const preset = untrack(o.preset);
    const params: PreparedCheckParams = { workspace, draft: untrack(o.draft) };
    if (preset !== undefined) params.preset = preset;
    let result: PreparedCheckResult;
    try {
      result = await o.request(params);
    } catch (err) {
      if (mine === asked) setState({ status: "unreachable", key, message: errorText(err) });
      return;
    }
    if (mine !== asked) return;
    if (result.status === "valid") {
      setState({ status: "valid", key, uses: result.uses, needsDialog: result.needsDialog, needs: result.needs });
      return;
    }
    const failed: CheckState = { status: "failed", key, message: result.message, fix: null, ...(result.line === undefined ? {} : { line: result.line }) };
    setState(failed);
    const fix = await fixOf(params, mine);
    if (fix !== null && mine === asked) setState({ ...failed, fix });
  };

  const schedule = (workspace: string, key: string | null, delay: number) => {
    stop();
    if (key === null) {
      setState({ status: "idle" });
      return;
    }
    setState({ status: "checking", key });
    const mine = asked;
    timer = setTimeout(() => {
      timer = undefined;
      void run(mine, workspace, key);
    }, delay);
  };

  createEffect(on([o.workspace, o.key], ([workspace, key]) => { schedule(workspace, key, o.delayMs ?? CHECK_DELAY_MS); }));
  onCleanup(stop);

  const valid = () => {
    const s = state();
    return s.status === "valid" && s.key === o.key() ? s : null;
  };
  return { state, valid, retry: () => { schedule(untrack(o.workspace), untrack(o.key), 0); } };
}
