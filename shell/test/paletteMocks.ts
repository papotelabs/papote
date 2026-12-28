// What the header search's tests (palette.test.ts, paletteDrawn.test.ts) put in place of the
// server, the keymap, Settings' index, the router and the toasts: each test file names these
// factories in its own vi.mock calls, and reads what they saw in `h`.

import { createSignal } from "solid-js";

export interface Ask { method: string; params: Record<string, unknown>; resolve: (v: unknown) => void; reject: (e: unknown) => void }

export const h = {
  asks: [] as Ask[],
  events: [] as ((e: { name: string; workspace: string; plugin: string; data: unknown }) => void)[],
  navigated: [] as string[],
  ran: [] as string[],
  toasts: [] as string[],
  drafts: [] as [string, string][],
  /** The workspace's list as this window holds it; null: not read yet. */
  held: null as Record<string, unknown> | null,
};

export function resetSeen(): void {
  h.asks.length = 0;
  h.navigated.length = 0;
  h.ran.length = 0;
  h.toasts.length = 0;
  h.drafts.length = 0;
  h.held = null;
}

const [status, setStatus] = createSignal<{ kind: string }>({ kind: "ready" });

const fakeConnection = {
  request: (method: string, params: Record<string, unknown>) => new Promise((resolve, reject) => { h.asks.push({ method, params, resolve, reject }); }),
  onPluginEvent: (fn: (typeof h.events)[number]) => { h.events.push(fn); return () => undefined; },
  status,
};

/** The client, its connection faked; with `real` (a drawn test, whose components follow more of
 * the connection), the rest of the real one behind the fake, never started. */
export const clientMock = (real?: { connection: object }) => ({
  ...real,
  connection: real === undefined ? fakeConnection : new Proxy(real.connection, {
    get: (target, name) => {
      if (name in fakeConnection) return fakeConnection[name as keyof typeof fakeConnection];
      const value: unknown = Reflect.get(target, name);
      return typeof value === "function" ? (value as (...a: unknown[]) => unknown).bind(target) : value;
    },
  }),
  setStatus,
  knownConversation: (id: string) => (id === "c1" ? { agent: "rust-engineer" } : undefined),
  topics: { peek: (topic: string) => (topic === "workspace/dev" && h.held !== null ? { conversations: h.held } : undefined) },
  createConversation: () => Promise.resolve("c9"),
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
});

const plugin = { id: "files", name: "Files", commands: [{ id: "open" }] };
const command = (owner: string, id: string, title: string) => ({
  def: { owner, ownerName: owner === "papote" ? "Papote" : "Files", id, title, scope: "global", defaults: [], locked: false, palette: true },
  run: () => { h.ran.push(`${owner}.${id}`); },
});
interface Place { workspace: string | null; commands: ReturnType<typeof command>[]; providers: unknown[]; plugins: unknown[] }
const [keyPlace, setKeyPlace] = createSignal<Place>({
  workspace: "dev",
  commands: [command("papote", "conversation.new", "New conversation"), command("papote", "shortcuts", "Keyboard shortcuts"), command("files", "reveal", "Reveal the main file")],
  providers: [{ key: "files.files", plugin, provider: { id: "files", title: "Files", icon: "file" } }],
  plugins: [],
});

export const keymapMock = () => ({ keyPlace, setKeyPlace, overrides: () => new Map() });

export const settingsIndexMock = () => ({
  settingsSearchEntries: () => [
    { category: "papote", categoryLabel: "Papote", page: "papote/keyboard-shortcuts", plugin: null, label: "Keyboard shortcuts", cards: [] },
    { category: "workspace", categoryLabel: "Workspace", page: "workspace/folder", plugin: null, label: "Folder", cards: [{ title: "Main working folder", description: "", anchor: "own-folder" }] },
  ],
});

export const routerMock = () => ({
  currentSearch: () => "",
  navigate: (to: string) => { h.navigated.push(to); },
  workspaceHref: (slug: string, c: string | null) => `/w/${slug}?c=${c ?? ""}`,
  settingsHref: (page: string, ws: string | null) => `/settings/${page}?ws=${ws ?? ""}`,
  pluginSettingsHref: (id: string, ws: string | null) => `/settings/plugins/plugin/${id}?ws=${ws ?? ""}`,
});

export const shellMenuMock = () => ({
  runCommand: (_ws: string, p: { id: string }, c: { id: string }) => { h.ran.push(`${p.id}.${c.id}`); return Promise.resolve(); },
});

export const toastsMock = () => ({
  toasts: { pushView: (_o: unknown, _id: unknown, _from: string, t: { text: string }) => { h.toasts.push(t.text); } },
});

export const draftsMock = () => ({ setDraft: (id: string, text: string) => { h.drafts.push([id, text]); } });

/** The questions of `method` sent so far, oldest first. */
export const pending = (method: string) => h.asks.filter((a) => a.method === method);

export function answerFiles(ids: string[], more = 0): void {
  const a = pending("plugin.search").at(-1);
  a?.resolve({ value: { seq: a.params.seq, more, results: ids.map((id) => ({ id, title: id, target: `file:${id}` })) } });
}

export function answerConversations(hits: { id: string; title: string; snippet?: unknown }[], total = hits.length): void {
  pending("conversation.search").at(-1)?.resolve({ results: hits.map((c) => ({ state: "working", lastActivity: 1, snippet: null, ...c })), total });
}
