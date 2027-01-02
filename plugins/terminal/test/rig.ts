// The Terminal tab's test rig: a fake backend over a list of sessions, as the core would answer
// the person, the tab started against a stand-in shell, and the lookups the tests share.

import { afterEach, expect, vi } from "vitest";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

export type Row = Record<string, unknown>;

/** The menu context of a running session's tab, beside its place and name. */
export const LIVE = { ended: false, restartable: false, restored: false } as const;

/** The core's refusal of a name that is too long, as the runner relays it (the code is lost). */
export const TOO_LONG = "terminal.rename: the name is at most 60 characters";

/** A backend over a list of sessions, as the core would answer the person. */
export class Backend {
  sessions: Row[] = [];
  next = 1;
  /** A refusal every rename gets, as the core's message. */
  refuseRename: string | null = null;
  /** A refusal every `order` gets. */
  refuseOrder: string | null = null;
  /** The layout's session ids, in its order: those the tab created, and any a test puts there. */
  layout: string[] = [];
  /** What the layout keeps of a session the core no longer has (a server restart), by id. */
  kept: Record<string, Row> = {};
  /** A refusal every `restart` gets, or only those of `refuseRestartOf` when it names sessions. */
  refuseRestart: string | null = null;
  /** The sessions whose `restart` gets `refuseRestart`; `null` for every one. */
  refuseRestartOf: string[] | null = null;

  /** A tab the layout keeps for a session that died with the server, at the end of the layout (an agent's names its `conversation`). */
  remember(session: string, profile: string, name: string | null = null, cwd = "C:\\work", conversation: string | null = null): void {
    this.kept[session] = { session, profile, name, cwd, ...(conversation === null ? {} : { conversation }) };
    this.layout.push(session);
  }

  /** The layout's tab of `id`, as the backend keeps it: an agent's names its conversation. */
  tabOf(id: string): Row {
    const row = this.sessions.find((s) => s.session === id);
    if (row) {
      const owner = row.owner as Row | undefined;
      return { session: id, profile: row.profile, name: row.name, cwd: row.cwd, ...(owner?.kind === "agent" ? { conversation: owner.conversation } : {}) };
    }
    return this.kept[id] ?? { session: id, profile: "pwsh", name: null, cwd: "C:\\work" };
  }
  look: Row = { fontSize: 15, cursorStyle: "bar", scrollback: 2000 };
  profiles = [
    { id: "powershell", name: "Windows PowerShell", icon: "terminal", source: "detected", default: false },
    { id: "pwsh", name: "PowerShell 7", icon: "square-terminal", source: "detected", default: true },
    { id: "cmd", name: "Command Prompt", icon: "terminal", source: "detected", default: false },
  ];

  /** The person's custom profiles, whole, as the backend keeps them. */
  custom: Row[] = [];
  /** A refusal every `save_profile` gets. */
  refuseSave: string | null = null;
  /** The tokens the command New terminal gave (`?new=<token>`), each good for one session. */
  newTokens: string[] = ["n1", "n2"];

  add(profile: string, extra: Row = {}): string {
    const id = `t_${this.next++}`;
    this.sessions.push({ session: id, name: null, profile, cwd: "C:\\work", owner: { kind: "person" }, state: "running", busy: false, ...extra });
    return id;
  }

  handlers() {
    return {
      // The backend's merge: the core's profiles, then the custom ones without their program.
      list_profiles: () => ({
        profiles: [...this.profiles, ...this.custom.map((p) => ({ id: p.id, name: p.name, icon: p.icon, source: "custom", default: false }))],
        chosenMissing: false,
      }),
      custom_profiles: () => ({ profiles: this.custom }),
      save_profile: (args: Row) => {
        if (this.refuseSave) throw new Error(this.refuseSave);
        const profile = { ...(args.profile as Row) };
        if (profile.id === undefined) {
          profile.id = `custom:p${this.custom.length + 1}`;
          this.custom.push(profile);
        } else {
          this.custom = this.custom.map((p) => (p.id === profile.id ? profile : p));
        }
        return { profile, profiles: this.custom };
      },
      remove_profile: (args: Row) => {
        this.custom = this.custom.filter((p) => p.id !== args.id);
        return { removed: true, profiles: this.custom };
      },
      list_sessions: () => ({ sessions: this.sessions }),
      take_new: (args: Row) => {
        const start = this.newTokens.includes(String(args.token));
        this.newTokens = this.newTokens.filter((t) => t !== args.token);
        return { start };
      },
      look: () => this.look,
      create: (args: Row) => {
        const cwd = typeof args.cwd === "string" ? args.cwd : "C:\\work";
        const id = this.add(String(args.profile), { cwd });
        this.layout.push(id);
        return { session: id, name: null, profile: args.profile, cwd, link: `terminal:${id}` };
      },
      layout: () => ({ tabs: this.layout.map((id) => this.tabOf(id)) }),
      // The backend's rules: a new session from the kept tab, in its place; tabs dropped without the core.
      restart: (args: Row) => {
        const old = String(args.session);
        if (this.refuseRestart && (this.refuseRestartOf === null || this.refuseRestartOf.includes(old))) throw new Error(this.refuseRestart);
        // Without a tab, the session the core still lists (an agent's that exited), at the end.
        const listed = this.sessions.some((s) => s.session === old);
        if (!this.layout.includes(old) && !listed) throw new Error(`restart: no tab of ${old} is kept`);
        const tab = this.tabOf(old);
        const id = this.add(String(tab.profile), { cwd: tab.cwd, name: tab.name });
        this.layout = this.layout.includes(old) ? this.layout.map((k) => (k === old ? id : k)) : [...this.layout, id];
        return { session: id, name: tab.name, profile: tab.profile, cwd: tab.cwd, link: `terminal:${id}` };
      },
      forget: (args: Row) => {
        const ids = args.sessions as string[];
        this.layout = this.layout.filter((id) => !ids.includes(id));
        return { tabs: this.layout.map((id) => this.tabOf(id)) };
      },
      order: (args: Row) => {
        if (this.refuseOrder) throw new Error(this.refuseOrder);
        const ids = args.sessions as string[];
        // The backend's rule: an id without a tab that the core lists (an agent's session the
        // person moved) gets one at the end; then the tabs it knows take the order, others ignored.
        for (const id of ids) if (!this.layout.includes(id) && this.sessions.some((s) => s.session === id)) this.layout.push(id);
        const known = ids.filter((id) => this.layout.includes(id));
        let k = 0;
        this.layout = this.layout.map((id) => (ids.includes(id) ? (known[k++] as string) : id));
        return { tabs: [] };
      },
      close: (args: Row) => {
        this.sessions = this.sessions.filter((s) => s.session !== args.session);
        this.layout = this.layout.filter((id) => id !== args.session);
        return { ended: true, exitCode: 0 };
      },
      rename: (args: Row) => {
        const name = typeof args.name === "string" && args.name.trim() !== "" ? args.name.trim() : null;
        if (name !== null && Array.from(name).length > 60) throw new Error(TOO_LONG);
        if (this.refuseRename) throw new Error(this.refuseRename);
        const row = this.sessions.find((s) => s.session === args.session);
        if (row) row.name = name;
        return { name };
      },
    };
  }
}

export let shell: FakeShell;
export let backend: Backend;

/** Starts the tab; `kept`: the view's store as a view before left it (a tab switch, a restart). */
export async function start(query: Record<string, string> = {}, setup: (b: Backend) => void = () => {}, kept?: ReadonlyMap<string, unknown>): Promise<void> {
  backend = new Backend();
  setup(backend);
  shell = new FakeShell(backend.handlers());
  for (const [key, value] of kept ?? []) shell.kept.set(key, value);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => {
  // Stops the tab's polling timer; none before the first test that started the tab.
  (shell as FakeShell | undefined)?.post({ t: "hidden" });
});

/** The strip's tabs in its children's order (a moved tab is a new node, created last). */
export const tabs = () => shell.find("ui-tabs").children.map((id) => shell.nodes.get(id) as Node);
export const terminal = (): Node => shell.one("ui-terminal");
export const handlerCalls = (name: string) => shell.calls.filter((c) => c.handler === name);
export const pressText = async (tag: string, text: string) => {
  shell.event(shell.byText(tag, text), "press");
  await shell.settle();
};
