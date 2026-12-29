// A plugin view's asks bound to its workspace and plugin (plugins/viewAsks.ts): `conversation.propose`
// then the new conversation opened in the panel, `plugin.notify`, and the turn ends of the
// workspace for the views that listen; its own store, `plugin.state.*` (plugins/viewState.ts); and
// the person's acts on its automations, `automation.*` (plugins/viewAutomation.ts). The workspace
// and plugin come from the shell's props (viewDeps), never from what the worker sent.

import { TurnEnds } from "../plugins/turnEnds";
import type { ViewAskDeps } from "../plugins/viewAsks";
import type { ViewAutomationDeps } from "../plugins/viewAutomation";
import type { ViewStateDeps } from "../plugins/viewState";
import { connection, topics } from "./client";
import { askStart } from "./conversationStart";
import { framedWorkspace, navigate } from "./router";
import { keepTab, workspaceHref } from "./routes";

/**
 * The views listening to turn ends, by workspace. While one listens, its workspace's topic is held:
 * the server tells `turn.ended` only to a connection watching `workspace/<slug>` (the open
 * workspace's panel holds it already; a view of another workspace, a lent one, would miss it).
 */
const turnEnds = new TurnEnds((workspace) => {
  const handle = topics.acquire(`workspace/${workspace}`);
  return () => { handle.release(); };
});

/** `turn.ended` is listened to from the first view that watches turns, never before. */
let listening = false;
function listenToTurnEnds(): void {
  if (listening) return;
  listening = true;
  connection.onTurnEnded((ended) => { turnEnds.deliver(ended); });
}

/** A view's own store (`plugin.state.*`) for `plugin` in `workspace`; null outside a workspace. */
export function viewStateDeps(workspace: string, plugin: string): ViewStateDeps | null {
  if (workspace === "") return null;
  return {
    get: async (keys) => (await connection.request("plugin.state.get", { workspace, plugin, ...(keys === undefined ? {} : { keys }) })).values,
    set: async (key, value) => {
      await connection.request("plugin.state.set", { workspace, plugin, key, value });
    },
  };
}

/**
 * The person's acts on the automations of `plugin` in `workspace` (`automation.approve`, `.runNow`,
 * `.revoke`): the shell sends them itself, the view naming the key and the hash alone. Null outside
 * a workspace.
 */
export function viewAutomationDeps(workspace: string, plugin: string): ViewAutomationDeps | null {
  if (workspace === "") return null;
  return {
    approve: (key, hash) => connection.request("automation.approve", { workspace, plugin, key, hash }),
    runNow: (key, hash) => connection.request("automation.runNow", { workspace, plugin, key, hash }),
    revoke: async (key) => {
      await connection.request("automation.revoke", { workspace, plugin, key });
    },
  };
}

/** What a view of `plugin` in `workspace` may ask. */
export function viewAskDeps(workspace: string, plugin: string, pluginName: string = plugin): ViewAskDeps {
  return {
    start: (conversations, signal) => askStart(workspace, plugin, pluginName, conversations, signal),
    propose: async (ask) => {
      const { conversation } = await connection.request("conversation.propose", { workspace, plugin, ...ask });
      // Opened in the panel, the tab shown kept when it is this workspace's (as a bell entry opens).
      navigate(keepTab(workspaceHref(workspace, conversation), window.location, framedWorkspace()));
      return { conversation };
    },
    notify: async (ask) => {
      await connection.request("plugin.notify", { workspace, plugin, ...ask });
    },
    watchTurns: (heard) => {
      listenToTurnEnds();
      return turnEnds.add(workspace, heard);
    },
  };
}
