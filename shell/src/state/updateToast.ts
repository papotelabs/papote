// The update digest's toast (state/updateDigest.ts): "Papote 0.3.0 is available", or "3 updates are
// available" once plugin updates join it, its one action View opening Settings › General when
// Papote is among them, else Settings › Marketplace, where the Updates strip lists them. Papote's
// own item exists inside the desktop app only: in a browser the update store stays empty and no
// Tauri module is loaded (state/updateClient.ts). Closing the toast leaves the gear's dot: only
// Later hides it.
//
// A security fix and a withdrawn version in use have a toast each of their own (wiki: Updates and
// distribution › Updates and the policy), told once per version per run as the digest is.

import { digestText, watchItems, watchUpdateDigest, type UpdateItem, type UpdateSource } from "./updateDigest";
import { updatesOn } from "./experimental";
import { updates } from "./updateClient";
import { navigate, route, workspaceParam } from "./router";
import { settingsHref } from "./routes";
import { TOAST_MAX_MS } from "./toastList";
import { toasts } from "./toasts";
import { ux } from "./pluginUpdateStrings";

/** The toasts' owner and keys: a newer digest replaces the one still shown. */
const OWNER = {};
const KEY = "updates";

/** The workspace on screen, kept as Settings' `?ws` so the page keeps its frame (as the gear does). */
function workspaceOnScreen(): string | null {
  const r = route();
  if (r.name === "workspace") return r.slug;
  if (r.name === "settings") return workspaceParam();
  return null;
}

/** What the plugin updates add: digest lines, and the news told on its own (pluginUpdateNews.ts). */
export interface PluginNewsSource {
  digest: () => readonly UpdateItem[];
  security: () => UpdateItem[];
  securityText: (items: readonly UpdateItem[]) => string;
  withdrawn: () => UpdateItem[];
  withdrawnText: (items: readonly UpdateItem[]) => string;
  /**
   * The boot's news is all in (the server's start check ended, or the wait ran out): until then
   * Papote's own item is held too, so the boot tells one digest (D21). Absent: no wait.
   */
  ready?: () => boolean;
}

let started = false;

/**
 * Raises the digest toast from now on, once only: Papote's item inside the desktop app, the
 * plugins' (when given) wherever the shell runs.
 */
export function startUpdateToasts(plugins?: PluginNewsSource): void {
  if (started || (!updates.state.desktop && plugins === undefined)) return;
  started = true;
  const toMarketplace = () => { navigate(settingsHref("marketplace", workspaceOnScreen())); };
  // Papote's own item only while Updates is on (Settings › Experimental); the plugins' news is
  // empty while plugin updates are off (pluginUpdates.ts holds no offer then).
  const papote: UpdateSource = {
    get status() { return updatesOn() && (plugins?.ready?.() ?? true) ? updates.state.status : null; },
    get laterVersion() { return updates.state.laterVersion; },
  };
  watchUpdateDigest(
    papote,
    (items) => {
      const papote = items.some((i) => i.plugin === undefined);
      toasts.pushView(
        OWNER,
        KEY,
        "Papote",
        // The news comes about 20 s after the start, when the person may be looking elsewhere: the
        // longest time a toast stays, still held while the pointer or focus is on it.
        { text: digestText(items), tone: "primary", action: { label: ux("toast.view") }, timeoutMs: TOAST_MAX_MS },
        papote ? () => { navigate(settingsHref("general", workspaceOnScreen())); } : toMarketplace,
      );
    },
    plugins?.digest,
  );
  if (plugins === undefined) return;
  watchItems(plugins.security, (items) => {
    if (items.length === 0) return;
    toasts.pushView(OWNER, "plugin-security", "Papote", { text: plugins.securityText(items), tone: "warning", action: { label: ux("toast.view") }, timeoutMs: TOAST_MAX_MS }, toMarketplace);
  });
  watchItems(plugins.withdrawn, (items) => {
    if (items.length === 0) return;
    toasts.pushView(OWNER, "plugin-withdrawn", "Papote", { text: plugins.withdrawnText(items), tone: "warning", action: { label: ux("toast.view") }, timeoutMs: TOAST_MAX_MS }, toMarketplace);
  });
}
