// The tabs a server restart ended (wiki: Terminal plugin, What happens to a session; step 18 part
// 3a). A server restart ends every session, but the backend's layout keeps each tab's profile, name,
// folder and place: a tab the layout names and the core no longer lists, at the tab's first listing,
// is a **restored** tab. Each is started again by itself, once, in its place (`reviveEach`); one
// whose restart is refused stays, shown ended, with Restart and Close. Never its output (Decision 7).
// No view here; the calls go through the `call` given.

import { createdOf, type Session } from "./model.ts";

/** One tab of the layout: what a Restart needs. */
export interface LayoutTab {
  session: string;
  profile: string;
  name: string | null;
  cwd: string | null;
  /** An agent's session the person moved (decision 23): its conversation's id; `null` for the person's. */
  conversation: string | null;
}

import { isObject } from "@papote/plugin/view";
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
 * agent's keeps its mark while it stays ended). Read once, at the first listing; a session seen
 * running and gone later is not one.
 */
export function restoredOf(tabs: readonly LayoutTab[], listed: readonly Session[]): Session[] {
  const live = new Set(listed.map((s) => s.id));
  return tabs.filter((t) => !live.has(t.session)).map((t) => ({
    id: t.session, name: t.name, profile: t.profile, cwd: t.cwd,
    state: "ended", exitCode: null, busy: false, programs: [], agent: t.conversation !== null, conversation: t.conversation, title: null, restored: true,
  }));
}

/** What starting the restored tabs again came to. */
export interface Revived {
  /** The new session's id by the old one's, for each tab started again. */
  made: Map<string, string>;
  /** The tabs that stay ended: their restart was refused. */
  left: Session[];
  /** The order of the tabs, each new id in the old one's place. */
  order: string[];
  /** The first tab that stays and why (`null`: an answer naming no session); `null` when none stays. */
  refused: { session: Session; error: unknown } | null;
}

/**
 * Starts each tab of `lost` again through `call` (`restart`: the same profile, folder and name, in
 * its place in the layout, as a session of the person's), one by one, each once. After a refusal the
 * layout is read again: another view of the tab may have restarted or closed the same tab meanwhile,
 * and a tab the layout no longer names is dropped rather than shown ended.
 */
export async function reviveEach(lost: readonly Session[], order: readonly string[], call: (handler: string, args: Record<string, unknown>) => Promise<unknown>): Promise<Revived> {
  const made = new Map<string, string>();
  let refused: { session: Session; error: unknown }[] = [];
  for (const session of lost) {
    try {
      const id = createdOf(await call("restart", { session: session.id }));
      if (id === null) refused.push({ session, error: null });
      else made.set(session.id, id);
    } catch (error) {
      refused.push({ session, error });
    }
  }
  let next = order.map((id) => made.get(id) ?? id);
  if (refused.length > 0) {
    const kept = await call("layout", {}).then(layoutTabs, () => null);
    if (kept !== null) {
      next = kept.map((t) => t.session);
      refused = refused.filter((r) => next.includes(r.session.id));
    }
  }
  return { made, left: refused.map((r) => r.session), order: next, refused: refused[0] ?? null };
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
