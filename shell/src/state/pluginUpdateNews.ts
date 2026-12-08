// What the plugin updates tell the person (wiki: Updates and distribution › Plugin updates,
// Discovery; Updates and the policy): at boot, once the server says its start check ended
// (`settled`, D21), every piece of news is a line of the one digest toast of Papote's own update
// ("3 updates are available"), security fixes and withdrawn versions first. News after that: each
// offer is a line of the digest, and a security fix or a withdrawn version in use gets a
// notification of its own (one notification per piece of news: it is not repeated in the digest).
// An offer the policy applies by itself (`automatic`, D22) is left out: the bell tells when it
// has. Under the policy **Never**, no toast at all: the strip and the Update buttons still list
// them. Each is told once per version per run (updateDigest's memory), whenever the offers change:
// after a daily check or Check now.
//
// The rules are pure. `pluginNews()` is not: it reads the stores for state/updateToast.ts and
// keeps the boot's one-shot state (`booted`, `asked`, `bootTold`), so it answers differently the
// second time on the same stores. Call it from one memo only (main.tsx's), never twice per change.

import type { PluginUpdatePolicy } from "@bindings/PluginUpdatePolicy";
import type { UpdateOffer } from "@bindings/UpdateOffer";
import type { WithdrawnVersion } from "@bindings/WithdrawnVersion";
import type { UpdateItem } from "./updateDigest";
import { newsMayBeTold, pluginUpdates } from "./pluginUpdates";
import { loadSources, sourcesState } from "./pluginSources";
import { loadRemote, remoteState } from "./remotePlugins";
import { uxCount } from "./pluginUpdateStrings";
import { startUpdateAll, updateBatch } from "./updateRun";
import { createEffect, createRoot } from "solid-js";

/** The plugin's name as the remote catalogue gives it, else its id. */
const pluginName = (id: string) => remoteState.plugins.find((p) => p.id === id)?.name ?? id;

/** Resolves once no Update all is under way (installed, cancelled, or none started). */
function whenBatchIdle(): Promise<void> {
  return new Promise((resolve) => {
    createRoot((dispose) => {
      createEffect(() => {
        if (updateBatch.phase !== "idle") return;
        queueMicrotask(dispose);
        resolve();
      });
    });
  });
}

/**
 * The digest toast's Update now, for the plugins: Update all on every offer, its one confirmation
 * in Settings › Marketplace (an offer adding a permission is left out for review, as there).
 * Resolves once that run has ended, so Papote's own install can wait for it.
 */
export async function updatePluginsNow(): Promise<void> {
  const started = startUpdateAll(pluginUpdates.offers, pluginName);
  // startUpdateAll leaves idle at once when it starts; still idle, there was nothing to run.
  if (updateBatch.phase === "idle") return;
  await started;
  await whenBatchIdle();
}

/** The news of the plugin updates, split by notification. */
export interface PluginNews {
  /** Lines of the digest. */
  digest: UpdateItem[];
  /** Security fixes: their own notification. */
  security: UpdateItem[];
  /** Versions in use their source withdrew (offered something newer or not): their own notification. */
  withdrawn: UpdateItem[];
}

const NONE: PluginNews = { digest: [], security: [], withdrawn: [] };

/**
 * Splits the offers and the withdrawn versions into the notifications that tell them. Pure.
 * An offer the policy applies by itself (`automatic`, D22) is left out: the bell entry with Undo
 * tells when it has. With `boot` (the news at boot, D21) everything is the one digest, the
 * security fixes first, then the withdrawn versions, then the rest.
 */
export function newsOf(
  offers: readonly UpdateOffer[],
  withdrawn: readonly WithdrawnVersion[],
  nameOf: (plugin: string) => string,
  policy: PluginUpdatePolicy | null,
  boot = false,
): PluginNews {
  if (policy === "never") return NONE;
  const item = (plugin: string, version: string): UpdateItem => ({ name: nameOf(plugin), version, plugin });
  const news: PluginNews = { digest: [], security: [], withdrawn: [] };
  for (const o of offers) {
    if (o.activeYanked) news.withdrawn.push(item(o.plugin, o.installed));
    else if (o.automatic) continue;
    else if (o.security) news.security.push(item(o.plugin, o.offered));
    else news.digest.push(item(o.plugin, o.offered));
  }
  for (const w of withdrawn) news.withdrawn.push(item(w.plugin, w.version));
  if (!boot) return news;
  return { digest: [...news.security, ...news.withdrawn, ...news.digest], security: [], withdrawn: [] };
}

const keyOf = (i: UpdateItem): string => `${i.plugin ?? i.name}@${i.version}`;

/** `news` without the items whose keys are in `told`. Pure. */
export function withoutTold(news: PluginNews, told: ReadonlySet<string>): PluginNews {
  const rest = (items: UpdateItem[]) => items.filter((i) => !told.has(keyOf(i)));
  return { digest: rest(news.digest), security: rest(news.security), withdrawn: rest(news.withdrawn) };
}

/** "Security fix: Files 1.2.1 is available", or how many. */
export function securityText(items: readonly UpdateItem[]): string {
  const [only] = items;
  return items.length === 1 && only !== undefined
    ? uxCount("notice.security", 1, { name: only.name, version: only.version })
    : uxCount("notice.security", items.length);
}

/** "Files 1.0.0, in use, was withdrawn by its source", or how many. */
export function withdrawnText(items: readonly UpdateItem[]): string {
  const [only] = items;
  return items.length === 1 && only !== undefined
    ? uxCount("notice.withdrawn", 1, { name: only.name, version: only.version })
    : uxCount("notice.withdrawn", items.length);
}

let asked = false;
/** The boot's digest was made (or there was nothing for it): later news is told on its own. */
let booted = false;
/** The items the boot digest told, which the news told on their own leaves out afterwards. */
const bootTold = new Set<string>();

/**
 * Whether the boot's digest may be told: the plugin updates were read and settled (or the wait
 * ran out), or they cannot be read at all, so Papote's own update is not held for them forever.
 */
export function newsReady(): boolean {
  return pluginUpdates.load.status === "error" || (pluginUpdates.load.status === "ready" && newsMayBeTold());
}

/** Test seam: forgets the boot, as a new run of the shell. */
export function resetPluginNews(): void {
  asked = false;
  booted = false;
  bootTold.clear();
}

/**
 * The news now, from the stores; nothing until the offers, the policy and the plugins' names have
 * been read, so a toast never names a plugin by its id when its name is coming. Reads the sources
 * (the policy) and the listing (the names) once, on the first offer: no view may be watching them.
 *
 * At boot (D21) it also waits for the server to say the start check ended (`settled`, or a bounded
 * wait for a server that does not): then every piece of news is one digest. News after that goes to
 * the digest, the security toast and the withdrawn toast as each is told, never twice.
 *
 * Not pure: it writes the boot's one-shot state and may start `loadSources`/`loadRemote`. Its one
 * caller is main.tsx's memo; a second reader would see the boot digest already told.
 */
export function pluginNews(): PluginNews {
  if (pluginUpdates.load.status !== "ready") return NONE;
  if (!newsMayBeTold()) return NONE;
  if (pluginUpdates.offers.length === 0 && pluginUpdates.withdrawn.length === 0) {
    booted = true;
    return NONE;
  }
  if (!asked) {
    asked = true;
    if (sourcesState.load.status === "loading") void loadSources();
    if (remoteState.load.status === "loading") void loadRemote();
  }
  if (sourcesState.load.status === "loading" || remoteState.load.status === "loading") return NONE;
  const nameOf = pluginName;
  const policy = sourcesState.updates?.policy ?? null;
  if (!booted) {
    booted = true;
    const news = newsOf(pluginUpdates.offers, pluginUpdates.withdrawn, nameOf, policy, true);
    for (const i of news.digest) bootTold.add(keyOf(i));
    return news;
  }
  return withoutTold(newsOf(pluginUpdates.offers, pluginUpdates.withdrawn, nameOf, policy), bootTold);
}
