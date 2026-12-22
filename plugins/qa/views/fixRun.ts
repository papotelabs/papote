// What a press on Fix or Fix all does: one `startConversations` call (the shell shows its own
// go-ahead card), then `markFixing` for each conversation that started, and the toasts. A Cancel
// changes nothing and says nothing. An agent the workspace lacks is retried once with the Assistant.

import { CallError, START_MAX, call, fail, isDeclined, reason, startConversations, toast, type StartConversation, type StartedConversation } from "@papote/plugin/view";
import type { Finding } from "../shared/types.ts";
import { TOAST } from "./failures.ts";
import { ASSISTANT, fixRequest } from "./fix.ts";
import type { Strings } from "./strings.ts";

let busy = false;

/** Whether a Fix is under way (its card is open or its answers are being kept). */
export const fixBusy = (): boolean => busy;

/** The conversations an error says did start (`data.started`), checked; none when it says nothing. */
function startedBy(error: unknown): StartedConversation[] {
  const list = error instanceof CallError ? error.data?.started : undefined;
  if (!Array.isArray(list)) return [];
  return (list as unknown[]).flatMap((item) => {
    const { id, title } = (typeof item === "object" && item !== null ? item : {}) as Record<string, unknown>;
    return typeof id === "string" && typeof title === "string" ? [{ id, title }] : [];
  });
}

/** Whether `error` says an agent of the request is not in the workspace. */
function unknownAgent(error: unknown): boolean {
  const message = error instanceof Error ? error.message : "";
  return /agent/i.test(message) && /unknown|not found|no such|does not exist|doesn't exist|not exist|lacks|no agent/i.test(message);
}

/** The entries with the agents `error` names (else every agent but the Assistant) replaced by the Assistant; null when none changes. */
function withAssistant(entries: readonly StartConversation[], error: unknown): StartConversation[] | null {
  const message = error instanceof Error ? error.message : "";
  const named = entries.some((e) => e.agent !== ASSISTANT && message.includes(e.agent));
  const out = entries.map((e) => (e.agent !== ASSISTANT && (!named || message.includes(e.agent)) ? { ...e, agent: ASSISTANT } : e));
  return out.some((e, i) => e.agent !== entries[i]?.agent) ? out : null;
}

/** How one `startConversations` call ended: the conversations started, a Cancel, or an error (with those that did start). */
export type Attempt = { started: StartedConversation[] } | { cancelled: true } | { error: unknown; started: StartedConversation[] };

/** Starts `entries` in one call, the shell's go-ahead card included; never rejects. */
export async function attempt(entries: readonly StartConversation[]): Promise<Attempt> {
  try {
    return { started: (await startConversations(entries)).started };
  } catch (error) {
    if (isDeclined(error)) return { cancelled: true };
    return { error, started: startedBy(error) };
  }
}

/** Marks `findings[i]` as being fixed in `started[i]`, in order; answers the failures, as their toasts' texts. */
async function keep(s: Strings, findings: readonly Finding[], started: readonly StartedConversation[]): Promise<string[]> {
  const failures: string[] = [];
  for (const [i, conversation] of started.entries()) {
    const finding = findings[i];
    if (!finding) break;
    try {
      await call("markFixing", { id: finding.id, conversation: { id: conversation.id, title: conversation.title } });
    } catch (error) {
      failures.push(s.t("markFixingFailed", { title: finding.title, reason: reason(error) }));
    }
  }
  return failures;
}

/**
 * Starts a fix conversation for each of `findings` (the first {@link START_MAX}; the toast says when
 * more remain) and marks each one that started as being fixed.
 */
export async function fixFindings(s: Strings, findings: readonly Finding[]): Promise<void> {
  if (busy || findings.length === 0) return;
  busy = true;
  try {
    const chosen = findings.slice(0, START_MAX);
    let entries: StartConversation[] = chosen.map((f) => fixRequest(f));
    let done = await attempt(entries);
    if ("error" in done && done.started.length === 0 && unknownAgent(done.error)) {
      const again = withAssistant(entries, done.error);
      if (again) {
        entries = again;
        done = await attempt(entries);
      }
    }
    if ("cancelled" in done) return;
    const failures = await keep(s, chosen, done.started);
    for (const text of failures) fail(text, { id: TOAST.fix });
    if ("error" in done) {
      fail(s.t("fixFailed", { reason: reason(done.error) }), { id: TOAST.fix });
      return;
    }
    const rest = findings.length - chosen.length;
    const text = s.plural("fixStarted", done.started.length);
    if (failures.length === 0) toast(rest > 0 ? `${text} ${s.t("fixRest", { rest })}` : text, { id: TOAST.fix });
  } finally {
    busy = false;
  }
}
