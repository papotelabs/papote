// Power plugins' interface modules (`ui.module`, wiki: Plugin sandbox › Changing the interface): each is imported, as
// a page view is (`plugin.view`, then a Blob URL), when its plugin becomes active, and its
// `start(papote)` called with the plugin's host API; what `start` answers runs when the plugin is
// no longer active (switched off, removed, another workspace shown, or read again, which starts it
// anew). A throw or a rejection is told in the console and by a toast signed with the plugin's
// name; it never breaks the shell. Mounted once, in App.

import type { PapoteHost } from "@papote/plugin/page";
import { For, createEffect, createMemo, onCleanup, untrack } from "solid-js";
import { isRecord } from "../../api/patch";
import { reasonOf } from "../../plugins/runtimeErrors";
import type { ActiveFile } from "../../plugins/takeover";
import { notePluginCodeRan } from "../../state/pageViews";
import { pageDeps, reloadsOf } from "../../state/plugins";
import { pluginHost } from "../../state/pluginHosts";
import { activeTakeover } from "../../state/takeover";
import { toasts } from "../../state/toasts";

/** What a plugin that declared no hooks is started with: no namespace. */
const NO_HOOKS: PapoteHost = Object.freeze({});

const sameFiles = (a: readonly ActiveFile[], b: readonly ActiveFile[]) => JSON.stringify(a) === JSON.stringify(b);

export function UiModules() {
  const workspace = () => activeTakeover().workspace;
  const modules = createMemo(() => activeTakeover().modules, [], { equals: sameFiles });
  return <For each={modules()}>{(m) => <UiModule workspace={workspace() ?? ""} module={m} />}</For>;
}

function UiModule(props: { workspace: string; module: ActiveFile }) {
  // One run per module: <For> makes a new one for another file.
  const m = untrack(() => props.module);
  const owner = {};
  const failed = (what: string, error: unknown): void => {
    console.error("%s's interface module %s:", m.pluginName, what, error);
    toasts.pushView(owner, "ui-module", m.pluginName, { text: `${m.pluginName}'s interface module ${what}: ${reasonOf(error)}`, tone: "danger", cause: reasonOf(error) }, null);
  };
  const papote = createMemo(() => pluginHost(props.workspace, m.plugin));
  createEffect(() => {
    reloadsOf(m.plugin);
    const host = papote() ?? NO_HOOKS;
    const deps = untrack(() => pageDeps(props.workspace, m.plugin, m.path, `ui.module:${m.path}`, m.pluginName));
    let ended = false;
    // Read after each wait: the plugin may have left meanwhile.
    const isEnded = () => ended;
    let cleanup: (() => void) | null = null;
    let url: string | null = null;
    const runCleanup = (fn: () => void) => {
      try {
        fn();
      } catch (error) {
        failed("failed as it stopped", error);
      }
    };
    onCleanup(() => {
      ended = true;
      const fn = cleanup;
      cleanup = null;
      if (fn) runCleanup(fn);
      if (url !== null) deps.revokeUrl?.(url);
    });
    const run = async () => {
      const source = await deps.load();
      if (isEnded()) return;
      url = deps.moduleUrl(source);
      notePluginCodeRan();
      const mod = await deps.importModule(url);
      if (isEnded()) return;
      const start: unknown = isRecord(mod) ? mod.start : undefined;
      if (typeof start !== "function") throw new Error("it exports no start function");
      const answer: unknown = await (start as (papote: PapoteHost) => unknown)(host);
      if (typeof answer !== "function") return;
      const fn = answer as () => void;
      // Ended while it started: its cleanup runs at once.
      if (isEnded()) runCleanup(fn);
      else cleanup = fn;
    };
    run().catch((error: unknown) => { if (!isEnded()) failed("failed", error); });
  });
  return null;
}
