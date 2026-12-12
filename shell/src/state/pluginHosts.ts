// The `papote` host API of each active power plugin (plugins/hostApi.ts), bound to the shell: the
// router, the workspaces, the header tabs and the conversations of the workspace shown, the theme
// and the keymap. One host per plugin while its interface changes are on (state/takeover.ts) and
// it declared hooks; it is ended, with its subscriptions, tokens and commands, when the plugin
// leaves the active set (switched off, removed, its hooks changed, another workspace shown).

import type { PapoteHost } from "@papote/plugin/page";
import { createEffect, createMemo, createRoot, createSignal, on } from "solid-js";
import { commandKey, keysOf } from "../keys/keymap";
import { makeHost, type HostDeps, type MadeHost } from "../plugins/hostApi";
import { hooksOf, type Takeover } from "../plugins/takeover";
import { themeTokens } from "../ui/plugins/themeTokens";
import { useWorkspace, workspaces } from "./client";
import { byRecent, presentConversations } from "./conversationGroups";
import { addHostCommand, removeHostCommand, removeHostCommands } from "./hostCommands";
import { keyPlace, overrides } from "./keymap";
import { startNewConversationWith } from "./layout";
import { pluginTabs, tabAt, usePlugins, workFacts } from "./plugins";
import { conversationParam, currentAddress, framedWorkspace, navigate, route, withConversation, workspaceHref } from "./router";
import { activeTakeover } from "./takeover";
import { themeMode } from "./theme";

/**
 * Calls `fn` with `read()`'s value each time it changes, compared by its JSON (a list read again
 * equal is no change), never at once; answers what stops it.
 */
export function watchValue<T>(read: () => T, fn: (value: T) => void): () => void {
  return createRoot((dispose) => {
    const value = createMemo(read, undefined, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
    createEffect(on(value, (v) => { fn(v); }, { defer: true }));
    return dispose;
  });
}

/** Each plugin's tokens on the page's root (`theme.setTokens`); for one name the first plugin by id wins. */
const tokenSets = new Map<string, Record<string, string>>();
const [tokensSet, setTokensSet] = createSignal(0);

function setPluginTokens(plugin: string, tokens: Record<string, string> | null): void {
  const before = tokenSets.get(plugin) ?? {};
  if (tokens === null || Object.keys(tokens).length === 0) tokenSets.delete(plugin);
  else tokenSets.set(plugin, tokens);
  const style = document.documentElement.style;
  const owners = [...tokenSets.keys()].sort((a, b) => a.localeCompare(b));
  for (const name of new Set([...Object.keys(before), ...Object.keys(tokens ?? {})])) {
    const owner = owners.find((id) => Object.hasOwn(tokenSets.get(id) ?? {}, name));
    const value = owner === undefined ? undefined : tokenSets.get(owner)?.[name];
    if (value === undefined) style.removeProperty(name);
    else style.setProperty(name, value);
  }
  setTokensSet((n) => n + 1);
}

let deps: HostDeps | null = null;

/** The shell's side of the host API, made once: its topics are held for the shell's life. */
function shellDeps(): HostDeps {
  if (deps) return deps;
  deps = createRoot(() => {
    const workspace = createMemo(() => framedWorkspace());
    const snapshot = useWorkspace(workspace);
    const plugins = usePlugins(workspace);
    const tabs = () => {
      const data = plugins().data;
      return pluginTabs(data, workFacts(data));
    };
    const made: HostDeps = {
      navigation: {
        current: currentAddress,
        go: (to, options) => { navigate(to, options); },
      },
      workspaces: {
        list: () => workspaces.list.map((w) => ({ slug: w.slug, name: w.name })),
        current: () => workspace(),
        open: (slug) => { navigate(workspaceHref(slug)); },
      },
      tabs: {
        list: () => tabs().map((t) => ({ id: t.segment, title: t.tab.title, plugin: t.plugin.id })),
        current: () => {
          const r = route();
          return r.name === "workspace" ? (tabAt(tabs(), r.tab)?.segment ?? null) : null;
        },
        open: (id) => {
          const slug = workspace();
          if (slug !== null) navigate(workspaceHref(slug, conversationParam(), id));
        },
      },
      conversations: {
        list: () => {
          const data = snapshot().data;
          if (!data || data.workspace.slug !== workspace()) return [];
          return presentConversations(data.conversations).sort(byRecent).map((c) => ({ id: c.id, title: c.title, updated: c.updatedAt }));
        },
        current: conversationParam,
        open: (id) => { navigate(withConversation(id)); },
        start: (prompt) => { startNewConversationWith(prompt); },
      },
      theme: {
        mode: themeMode,
        tokens: () => {
          tokensSet();
          return themeTokens(themeMode());
        },
        setTokens: setPluginTokens,
      },
      commands: {
        list: () => keyPlace().commands.filter((c) => c.def.palette).map((c) => ({
          id: commandKey(c.def.owner, c.def.id),
          title: c.def.title,
          owner: c.def.ownerName,
          keys: [...keysOf(c.def, overrides())],
        })),
        add: (plugin, pluginName, command) => { addHostCommand(plugin, pluginName, command); },
        remove: removeHostCommand,
        removeAll: removeHostCommands,
      },
      watch: watchValue,
    };
    return made;
  });
  return deps;
}

/** The hosts made, by plugin id, with what they were made for. */
const hosts = new Map<string, { key: string; made: MadeHost }>();

/** What a plugin's host is made for: its workspace and its hooks; null when it gets none. */
function hostKey(takeover: Takeover, plugin: string): string | null {
  const hooks = takeover.workspace === null ? null : hooksOf(takeover, plugin);
  return hooks === null ? null : `${takeover.workspace ?? ""}\n${JSON.stringify(hooks.hooks)}`;
}

let sweeping = false;

/** Ends the hosts of plugins no longer active, or active with other hooks; watched for the shell's life. */
function sweep(): void {
  if (sweeping) return;
  sweeping = true;
  createRoot(() => {
    createEffect(() => {
      const takeover = activeTakeover();
      for (const [plugin, entry] of hosts) {
        if (hostKey(takeover, plugin) === entry.key) continue;
        hosts.delete(plugin);
        entry.made.dispose();
      }
    });
  });
}

/**
 * The host API of `plugin` in `workspace`: present while its interface changes are on and it
 * declared hooks, the same object for as long as that holds. Reactive: it changes when the plugin
 * leaves or comes back. Its page views and its `ui.module` receive it.
 */
export function pluginHost(workspace: string, plugin: string): PapoteHost | undefined {
  sweep();
  const takeover = activeTakeover();
  if (takeover.workspace !== workspace) return undefined;
  const key = hostKey(takeover, plugin);
  const hooks = hooksOf(takeover, plugin);
  if (key === null || hooks === null) return undefined;
  const entry = hosts.get(plugin);
  if (entry?.key === key) return entry.made.host;
  entry?.made.dispose();
  const made = makeHost({ id: plugin, name: hooks.pluginName }, hooks.hooks, shellDeps());
  hosts.set(plugin, { key, made });
  return made.host;
}
