// The Ctrl K palette (wiki: Plugin manifest, "Keys and focus scopes"; Core slot handlers,
// "shell.search"): open or not, its query, the providers' answers, and running what is picked.
// Drawn by ui/keys/Palette.tsx; the commands and providers come from keyPlace (state/keymap.ts).

import { createSignal, untrack } from "solid-js";
import { PaletteSearch, SEARCH_DEFAULTS, searchParams, type ProviderRef } from "../keys/paletteSearch";
import type { ProviderAnswer, SearchResult } from "../keys/searchResults";
import { connection, messageOf } from "./client";
import { keyPlace } from "./keymap";
import { ps } from "./paletteStrings";
import { currentLocale } from "./locale";
import { currentSearch, navigate } from "./router";
import { runCommand } from "./shellMenu";
import { statusLinkRoute } from "./statusLink";
import { toasts } from "./toasts";

const [open, setOpen] = createSignal(false);
const [query, setQueryText] = createSignal("");
const [answers, setAnswers] = createSignal<ProviderAnswer[]>([]);
const [pending, setPending] = createSignal(0);
export const paletteOpen = open;
export const paletteQuery = query;
export const paletteAnswers = answers;
export const palettePending = pending;

/** The address the palette opened over: `context.route` of every call it makes. */
let openedOver = "";

function here(): string {
  return `${window.location.pathname}${currentSearch()}`;
}

const search = new PaletteSearch({
  call: (provider, params) => {
    const workspace = keyPlace().workspace;
    if (workspace === null) return Promise.reject(new Error("no workspace"));
    const entry = keyPlace().providers.find((p) => p.key === provider.key)?.provider;
    if (entry === undefined) return Promise.reject(new Error("the provider went away"));
    const ask = searchParams(workspace, { plugin: provider.plugin, id: entry.id }, params, openedOver, currentLocale());
    return connection.request("plugin.search", ask).then((answer) => answer.value);
  },
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (timer) => { clearTimeout(timer as ReturnType<typeof setTimeout>); },
  pauseMs: SEARCH_DEFAULTS.pauseMs,
  timeoutMs: SEARCH_DEFAULTS.timeoutMs,
  limit: SEARCH_DEFAULTS.limit,
  onChange: (list, waiting) => {
    setAnswers(list);
    setPending(waiting);
  },
  // Skipped, and said in the console without the error's data: the palette goes on without it.
  onFailure: (provider) => { console.warn(`Ctrl K: the search provider ${provider.key} failed or answered nonsense; skipped.`); },
});

// A provider's late detail (`search.update`), through its plugin's events.
connection.onPluginEvent((event) => {
  if (event.name === "search.update" && untrack(() => open() && event.workspace === keyPlace().workspace)) search.update(event.plugin, event.data);
});

function providerRefs(): ProviderRef[] {
  return keyPlace().providers.map((p) => ({ key: p.key, plugin: p.plugin.id, title: p.provider.title }));
}

export function openPalette(): void {
  if (open()) return;
  openedOver = here();
  setQueryText("");
  search.query("", []);
  setOpen(true);
}

export function closePalette(): void {
  if (!open()) return;
  setOpen(false);
  search.stop();
  setAnswers([]);
  setPending(0);
}

export function togglePalette(): void {
  if (open()) closePalette();
  else openPalette();
}

export function setPaletteQuery(text: string): void {
  setQueryText(text);
  search.query(text, keyPlace().workspace === null ? [] : providerRefs());
}

/** The palette's own commands run with this context: where it opened. */
export function paletteContext(): Record<string, unknown> {
  return { route: openedOver || here() };
}

const owner = {};
function failed(sign: string, error: unknown): void {
  toasts.pushView(owner, null, sign, { text: messageOf(error), tone: "danger", cause: messageOf(error) }, null);
}

/** Opens a result's link through its scheme's owner (`link.resolve`), then goes to its route. */
async function openTarget(workspace: string, result: SearchResult, sign: string): Promise<void> {
  const answer = await connection.request("link.resolve", { workspace, links: [result.target ?? ""] });
  const first = answer.results[0];
  if (first === undefined) throw new Error(ps("run.cannotOpen", { title: result.title }));
  if ("error" in first) throw new Error(first.message ?? ps("run.cannotOpen", { title: result.title }));
  const to = statusLinkRoute(first.route);
  if (to === null) throw new Error(ps("run.badLink", { plugin: sign }));
  navigate(to);
}

/** Runs a provider's result: its action (a route, or a command of its own plugin) or its target. */
export async function runResult(result: SearchResult): Promise<void> {
  const place = keyPlace();
  const provider = place.providers.find((p) => p.key === result.provider);
  const sign = provider?.plugin.name ?? result.plugin;
  const workspace = place.workspace;
  closePalette();
  if (workspace === null || !provider) return;
  try {
    if (result.action && "route" in result.action) {
      const to = statusLinkRoute(result.action.route);
      if (to === null) throw new Error(ps("run.badRoute", { plugin: sign }));
      navigate(to);
    } else if (result.action) {
      const id = result.action.command;
      const command = provider.plugin.commands.find((c) => c.id === id);
      if (!command) throw new Error(ps("run.noCommand", { plugin: sign, command: id }));
      await runCommand(workspace, provider.plugin, command, { ...paletteContext(), args: result.action.args });
    } else {
      await openTarget(workspace, result, sign);
    }
  } catch (error) {
    failed(sign, error);
  }
}

