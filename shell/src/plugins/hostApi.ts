// The `papote` host API a power plugin's page code receives (wiki: Plugin sandbox › Hooks): only the
// namespaces its manifest's `ui.hooks` declares, and their writers only with `"write"`. Every
// `onChange` is a subscription the host ends with the plugin, as are the tokens it set and the
// commands it added; a plugin callback that throws (or rejects) is caught and logged with the
// plugin's name. What it reads and drives comes through `HostDeps`, so tests drive it with fakes;
// state/pluginHosts.ts binds the shell's own.

import type { HookAccess } from "@bindings/HookAccess";
import type { UiHook } from "@bindings/UiHook";
import type {
  PapoteCommand,
  PapoteCommandInfo,
  PapoteCommands,
  PapoteConversation,
  PapoteConversations,
  PapoteHost,
  PapoteNavigation,
  PapoteTab,
  PapoteTabs,
  PapoteTheme,
  PapoteThemeChange,
  PapoteUnsubscribe,
  PapoteWorkspace,
  PapoteWorkspaces,
} from "@papote/plugin/page";
import { isRecord } from "../api/patch";
import { reasonOf } from "./runtimeErrors";

/** What the host reads and drives: reads are reactive, followed with `watch`. */
export interface HostDeps {
  navigation: {
    current: () => string;
    go: (to: string, options: { replace?: boolean }) => void;
  };
  workspaces: {
    list: () => PapoteWorkspace[];
    current: () => string | null;
    open: (slug: string) => void;
  };
  tabs: {
    list: () => PapoteTab[];
    current: () => string | null;
    open: (id: string) => void;
  };
  conversations: {
    list: () => PapoteConversation[];
    current: () => string | null;
    open: (id: string) => void;
    start: (prompt: string) => void;
  };
  theme: {
    mode: () => "light" | "dark";
    tokens: () => Record<string, string>;
    /** Sets this plugin's tokens on the page's root, replacing its earlier ones; null removes them. */
    setTokens: (plugin: string, tokens: Record<string, string> | null) => void;
  };
  commands: {
    list: () => PapoteCommandInfo[];
    /** Adds or replaces a command of the plugin; throws when its id or a key is refused. */
    add: (plugin: string, pluginName: string, command: { id: string; title: string; keys: string[]; run: () => void }) => void;
    remove: (plugin: string, id: string) => void;
    removeAll: (plugin: string) => void;
  };
  /** Calls `fn` with `read()`'s value each time it changes (not at once); answers what stops it. */
  watch: <T>(read: () => T, fn: (value: T) => void) => () => void;
  /** Where a failing plugin callback is told; `console.error` by default. */
  error?: (message: string, detail: unknown) => void;
}

/** The plugin the host is for. */
export interface HostPlugin {
  id: string;
  name: string;
}

/** A host and what ends it. */
export interface MadeHost {
  host: PapoteHost;
  /** Ends every subscription, removes the tokens set and the commands added; the host then reads as empty and drives nothing. */
  dispose: () => void;
}

/** A command id: as a manifest command's. */
const COMMAND_ID = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$/;

/** An address of Papote's own: a path, never another origin (`//host`, `\`). */
function isOwnAddress(to: unknown): to is string {
  return typeof to === "string" && to.startsWith("/") && !to.startsWith("//") && !to.includes("\\");
}

/** What each namespace builder shares: whether the host has ended, and the guarded subscribe. */
interface HostContext {
  plugin: HostPlugin;
  deps: HostDeps;
  /** Whether the host was disposed. */
  ended: () => boolean;
  /** A writer's check: refused once ended. */
  live: () => boolean;
  /** Runs plugin code: a throw or a rejection is logged, never thrown into the shell. */
  guard: (fn: () => unknown) => void;
  /** Follows `read`, telling `fn` what `pick` takes of each new value. */
  subscribe: <T>(read: () => T, fn: unknown, pick?: (value: T) => unknown) => PapoteUnsubscribe;
}

/** The custom properties a `setTokens` call names, with their `--` prefix; throws a `TypeError` for a refused one. */
function cleanTokens(tokens: Record<string, unknown>): Record<string, string> {
  const clean: Record<string, string> = {};
  for (const [name, value] of Object.entries(tokens)) {
    if (typeof value !== "string") throw new TypeError(`theme.setTokens: the value of ${name} must be text.`);
    const prop = name.startsWith("--") ? name : `--${name}`;
    if (!/^--[A-Za-z0-9_-]{1,64}$/.test(prop)) throw new TypeError(`theme.setTokens: ${name} is not a custom property name.`);
    clean[prop] = value;
  }
  return clean;
}

/** Checks the argument of `commands.add`; throws a `TypeError` for a refused one. */
function checkCommand(command: unknown): asserts command is PapoteCommand {
  if (!isRecord(command)) throw new TypeError("commands.add: give { id, title, run }.");
  const { id, title, keys, run } = command as Partial<PapoteCommand>;
  if (typeof id !== "string" || !COMMAND_ID.test(id)) throw new TypeError("commands.add: id must be letters, digits, _, - and ., at most 64.");
  if (typeof title !== "string" || title.trim() === "") throw new TypeError("commands.add: give a title.");
  if (typeof run !== "function") throw new TypeError("commands.add: give a run function.");
  if (keys !== undefined && !(Array.isArray(keys) && keys.every((k) => typeof k === "string"))) throw new TypeError("commands.add: keys must be a list of keys.");
}

function navigationApi(c: HostContext, write: boolean): PapoteNavigation {
  const { deps } = c;
  const navigation: PapoteNavigation = {
    current: () => (c.ended() ? "" : deps.navigation.current()),
    onChange: (fn) => c.subscribe(deps.navigation.current, fn),
  };
  if (write) {
    navigation.go = (to, options) => {
      if (!isOwnAddress(to)) throw new TypeError("navigation.go: give an address of Papote's, starting with /.");
      if (c.live()) deps.navigation.go(to, { replace: isRecord(options) && options.replace === true });
    };
  }
  return Object.freeze(navigation);
}

function workspacesApi(c: HostContext, write: boolean): PapoteWorkspaces {
  const { deps } = c;
  const workspaces: PapoteWorkspaces = {
    list: () => (c.ended() ? [] : deps.workspaces.list()),
    current: () => (c.ended() ? null : deps.workspaces.current()),
    onChange: (fn) => c.subscribe(() => ({ current: deps.workspaces.current(), list: deps.workspaces.list() }), fn, (v) => v.current),
  };
  if (write) {
    workspaces.open = (slug) => {
      if (!deps.workspaces.list().some((w) => w.slug === slug)) throw new TypeError(`workspaces.open: there is no workspace ${slug}.`);
      if (c.live()) deps.workspaces.open(slug);
    };
  }
  return Object.freeze(workspaces);
}

function tabsApi(c: HostContext, write: boolean): PapoteTabs {
  const { deps } = c;
  const tabs: PapoteTabs = {
    list: () => (c.ended() ? [] : deps.tabs.list()),
    current: () => (c.ended() ? null : deps.tabs.current()),
    onChange: (fn) => c.subscribe(() => ({ current: deps.tabs.current(), list: deps.tabs.list() }), fn, (v) => v.current),
  };
  if (write) {
    tabs.open = (id) => {
      if (!deps.tabs.list().some((t) => t.id === id)) throw new TypeError(`tabs.open: there is no tab ${id}.`);
      if (c.live()) deps.tabs.open(id);
    };
  }
  return Object.freeze(tabs);
}

function conversationsApi(c: HostContext, write: boolean): PapoteConversations {
  const { deps } = c;
  const conversations: PapoteConversations = {
    list: () => (c.ended() ? [] : deps.conversations.list()),
    current: () => (c.ended() ? null : deps.conversations.current()),
    onChange: (fn) => c.subscribe(() => ({ current: deps.conversations.current(), list: deps.conversations.list() }), fn, (v) => v.current),
  };
  if (write) {
    conversations.open = (id) => {
      if (!deps.conversations.list().some((x) => x.id === id)) throw new TypeError(`conversations.open: there is no conversation ${id} here.`);
      if (c.live()) deps.conversations.open(id);
    };
    conversations.start = (options) => {
      const prompt: unknown = isRecord(options) ? options.prompt : undefined;
      if (prompt !== undefined && typeof prompt !== "string") throw new TypeError("conversations.start: prompt must be text.");
      if (c.live()) deps.conversations.start(prompt ?? "");
    };
  }
  return Object.freeze(conversations);
}

function themeApi(c: HostContext, write: boolean): PapoteTheme {
  const { deps } = c;
  const read = (): PapoteThemeChange => ({ mode: deps.theme.mode(), tokens: deps.theme.tokens() });
  const theme: PapoteTheme = {
    mode: () => deps.theme.mode(),
    tokens: () => (c.ended() ? {} : deps.theme.tokens()),
    onChange: (fn) => c.subscribe(read, fn),
  };
  if (write) {
    theme.setTokens = (tokens) => {
      if (tokens !== null && !isRecord(tokens)) throw new TypeError("theme.setTokens: give a record of names and values, or null.");
      const clean = tokens === null ? null : cleanTokens(tokens);
      if (c.live()) deps.theme.setTokens(c.plugin.id, clean);
    };
  }
  return Object.freeze(theme);
}

function commandsApi(c: HostContext, write: boolean): PapoteCommands {
  const { deps, plugin } = c;
  const commands: PapoteCommands = {
    list: () => (c.ended() ? [] : deps.commands.list()),
  };
  if (write) {
    commands.add = (command: PapoteCommand) => {
      checkCommand(command);
      const { id, title, keys, run } = command;
      if (!c.live()) return;
      deps.commands.add(plugin.id, plugin.name, { id, title, keys: keys ?? [], run: () => { if (!c.ended()) c.guard(() => run.call(command)); } });
    };
    commands.remove = (id) => {
      if (c.live() && typeof id === "string") deps.commands.remove(plugin.id, id);
    };
  }
  return Object.freeze(commands);
}

/**
 * The host API for `plugin`, with the namespaces of `hooks` (writers only with `"write"`). Its
 * methods throw a `TypeError` for an argument they refuse; once disposed, reads answer nothing
 * and writers do nothing.
 */
export function makeHost(plugin: HostPlugin, hooks: Partial<Record<UiHook, HookAccess>>, deps: HostDeps): MadeHost {
  let ended = false;
  const stops = new Set<() => void>();
  const report = deps.error ?? ((message: string, detail: unknown) => { console.error(message, detail); });
  const failed = (error: unknown) => { report(`Papote: ${plugin.name}'s interface code failed: ${reasonOf(error)}`, error); };
  const guard = (fn: () => unknown) => {
    try {
      const answer = fn();
      if (answer instanceof Promise) answer.catch(failed);
    } catch (error) {
      failed(error);
    }
  };
  const subscribe = <T, U = T>(read: () => T, fn: unknown, pick: (value: T) => U = (v) => v as unknown as U): PapoteUnsubscribe => {
    if (ended || typeof fn !== "function") return () => undefined;
    const call = fn as (value: U) => unknown;
    const stop = deps.watch(read, (value) => { if (!ended) guard(() => call(pick(value))); });
    const unsubscribe = () => {
      if (!stops.delete(unsubscribe)) return;
      stop();
    };
    stops.add(unsubscribe);
    return unsubscribe;
  };
  const context: HostContext = { plugin, deps, ended: () => ended, live: () => !ended, guard, subscribe };
  const writes = (hook: UiHook) => hooks[hook] === "write";
  const has = (hook: UiHook) => hooks[hook] === "read" || hooks[hook] === "write";

  const host: { -readonly [K in keyof PapoteHost]: PapoteHost[K] } = {};
  if (has("navigation")) host.navigation = navigationApi(context, writes("navigation"));
  if (has("workspaces")) host.workspaces = workspacesApi(context, writes("workspaces"));
  if (has("tabs")) host.tabs = tabsApi(context, writes("tabs"));
  if (has("conversations")) host.conversations = conversationsApi(context, writes("conversations"));
  if (has("theme")) host.theme = themeApi(context, writes("theme"));
  if (has("commands")) host.commands = commandsApi(context, writes("commands"));

  const dispose = () => {
    if (ended) return;
    ended = true;
    for (const stop of stops) stop();
    stops.clear();
    if (writes("theme")) deps.theme.setTokens(plugin.id, null);
    if (writes("commands")) deps.commands.removeAll(plugin.id);
  };
  return { host: Object.freeze(host), dispose };
}
