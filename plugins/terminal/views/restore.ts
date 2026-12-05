// The ended tabs (wiki: Terminal plugin, What happens to a session; step 18 part 3a). A server
// restart ends every session, but the backend's layout keeps each tab's profile, name, folder and
// place: a tab the layout names and the core no longer lists, at the tab's first listing, is shown
// as a **restored** tab, ended, with Restart. Never its output (Decision 7). Pure: no view, no calls.

import type { Session } from "./model.ts";

/** One tab of the layout: what a Restart needs. */
export interface LayoutTab {
  session: string;
  profile: string;
  name: string | null;
  cwd: string | null;
  /** An agent's session the person moved (decision 23): its conversation's id; `null` for the person's. */
  conversation: string | null;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const nonEmpty = (v: unknown): v is string => typeof v === "string" && v.trim() !== "";

/** The tabs of a `layout` answer, in its order; `null` when it is not one. A malformed tab is skipped. */
export function layoutTabs(answer: unknown): LayoutTab[] | null {
  if (!isObject(answer) || !Array.isArray(answer.tabs)) return null;
  const out: LayoutTab[] = [];
  for (const tab of answer.tabs) {
    if (!isObject(tab) || !nonEmpty(tab.session) || out.some((t) => t.session === tab.session)) continue;
    out.push({
      session: tab.session,
      profile: typeof tab.profile === "string" ? tab.profile : "",
      name: nonEmpty(tab.name) ? tab.name : null,
      cwd: nonEmpty(tab.cwd) ? tab.cwd : null,
      conversation: nonEmpty(tab.conversation) ? tab.conversation : null,
    });
  }
  return out;
}

/**
 * The restored tabs: those of `tabs` whose session `listed` does not hold, as ended sessions (an
 * agent's keeps its mark). Read once, at the first listing; a session seen running and gone later
 * is not one.
 */
export function restoredOf(tabs: readonly LayoutTab[], listed: readonly Session[]): Session[] {
  const live = new Set(listed.map((s) => s.id));
  return tabs.filter((t) => !live.has(t.session)).map((t) => ({
    id: t.session, name: t.name, profile: t.profile, cwd: t.cwd,
    state: "ended", exitCode: null, busy: false, programs: [], agent: t.conversation !== null, conversation: t.conversation, title: null, restored: true,
  }));
}

/**
 * A session that can be started anew from its tab: any ended one. An agent's starts again as the
 * person's (the backend reads its profile and folder from the core when the layout has no tab).
 */
export function restartable(session: Session): boolean {
  return session.state === "ended";
}

/** What closing several tabs came to: those gone, and why the others stay. */
export interface Closed {
  gone: Set<string>;
  failed: { id: string; error: unknown }[];
}

/**
 * Closes the tabs of `ids` through `call`: those of `restored` dropped from the layout in one
 * `forget` (no core session to close), any other closed in the core, one by one.
 */
export async function closeEach(ids: readonly string[], restored: ReadonlySet<string>, call: (handler: string, args: Record<string, unknown>) => Promise<unknown>): Promise<Closed> {
  const out: Closed = { gone: new Set(), failed: [] };
  const forget = ids.filter((id) => restored.has(id));
  if (forget.length > 0) {
    try {
      await call("forget", { sessions: forget });
      for (const id of forget) out.gone.add(id);
    } catch (error) {
      out.failed.push({ id: forget[0] as string, error });
    }
  }
  for (const id of ids.filter((k) => !restored.has(k))) {
    try {
      await call("close", { session: id });
      out.gone.add(id);
    } catch (error) {
      out.failed.push({ id, error });
    }
  }
  return out;
}

/** The session to show once `gone` are closed: the first left at or after `shown`'s place, else the last before it. */
export function afterRemoving(before: readonly Session[], gone: ReadonlySet<string>, shown: string | null): string | null {
  const at = Math.max(before.findIndex((s) => s.id === shown), 0);
  const after = before.slice(at).find((s) => !gone.has(s.id));
  if (after) return after.id;
  return before.slice(0, at).reverse().find((s) => !gone.has(s.id))?.id ?? null;
}
