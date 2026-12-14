// The update digest's toast (state/updateDigest.ts): "Papote 0.3.0 is available", or "3 updates are
// available" once plugin updates join it. Its one action is Update now: it opens the Update all
// confirmation of Settings › Marketplace, Papote's update listed first when on offer (state/
// updateRun.ts installs it last, once). Without the plugins' news, Papote's update alone downloads,
// installs once no turn is working (updates.updateNow) and opens Settings › Papote › Updates. Papote's
// own item exists inside the desktop app only: in a browser the update store stays empty and no
// Tauri module is loaded (state/updateClient.ts). Closing the toast leaves the gear's dot: only
// Later hides it.
//
// A security fix and a withdrawn version in use have a toast each of their own (wiki: Updates and
// distribution › Updates and the policy), told once per version per run as the digest is.

import { digestText, watchItems, watchUpdateDigest, type UpdateItem, type UpdateSource } from "./updateDigest";
import { updatesOn } from "./experimental";
import { updates } from "./updateClient";
import { framedWorkspace, navigate } from "./router";
import { marketplaceHref, settingsHref } from "./routes";
import { TOAST_MAX_MS } from "./toastList";
import { toasts } from "./toasts";
import { ux } from "./pluginUpdateStrings";

/** The toasts' owner and keys: a newer digest replaces the one still shown. */
const OWNER = {};
const KEY = "updates";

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
  /** Update now: opens the Update all confirmation, Papote's update included. Absent: View. */
  openUpdateAll?: () => void;
}

let started = false;

/**
 * Raises the digest toast from now on, once only: Papote's item inside the desktop app, the
 * plugins' (when given) wherever the shell runs.
 */
export function startUpdateToasts(plugins?: PluginNewsSource): void {
  if (started || (!updates.state.desktop && plugins === undefined)) return;
  started = true;
  const toMarketplace = () => { navigate(marketplaceHref(framedWorkspace())); };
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
      const toGeneral = () => { navigate(settingsHref("papote/updates", framedWorkspace())); };
      // With the plugins' news wired (`openUpdateAll`), Update now opens the Update all
      // confirmation of Settings › Marketplace, Papote's own update listed first when on offer,
      // alone ("Update Papote?") when it is the only one: Papote is installed by that run only.
      // Without it, Papote's update alone downloads and installs once no turn is working.
      const onlyPapote = papote && items.length === 1;
      const openAll = plugins?.openUpdateAll;
      const runOf = (): (() => void) => {
        if (openAll !== undefined) return () => { toMarketplace(); openAll(); };
        if (onlyPapote) return () => { void updates.updateNow(); toGeneral(); };
        return papote ? toGeneral : toMarketplace;
      };
      const run = runOf();
      const label = onlyPapote || openAll !== undefined ? "toast.updateNow" : "toast.view";
      toasts.pushView(
        OWNER,
        KEY,
        "Papote",
        // The news comes about 20 s after the start, when the person may be looking elsewhere: the
        // longest time a toast stays, still held while the pointer or focus is on it.
        { text: digestText(items), tone: "primary", action: { label: ux(label) }, timeoutMs: TOAST_MAX_MS },
        run,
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
