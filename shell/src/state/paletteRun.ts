// Running what the header search found: a command, a provider's result (its action, a route or a
// command of its own plugin, or its link), a workspace (where it was left), a conversation (where
// the agents menu's row leads: in place in the workspace on screen), a Settings page, or "Ask in a
// new conversation" (a new conversation with the text as its draft, never sent). What was opened
// is noted in Recent; a result that can no longer be opened leaves it, unless the connection was
// what failed.

import type { Hit } from "../keys/searchHits";
import type { SearchResult } from "../keys/searchResults";
import { connection, createConversation, messageOf } from "./client";
import { setDraft } from "./drafts";
import { keyPlace } from "./keymap";
import { clearPaletteRecent, closePalette, paletteContext, retryPaletteKind } from "./palette";
import { nameHref } from "./paletteNames";
import { ps } from "./paletteStrings";
import { currentAddress, framedWorkspace, navigate, pluginSettingsHref, settingsHref, workspaceHref } from "./router";
import { SETTINGS_PAGE_IDS, type SettingsPageId } from "./settingsCategories";
import { dropRecent, recordRecent } from "./searchRecent";
import { runCommand } from "./shellMenu";
import { statusLinkRoute } from "./statusLink";
import { toasts } from "./toasts";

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

/**
 * Runs a provider's result: its action (a route, or a command of its own plugin) or its target.
 * Answers whether it could; why not is said in a toast.
 */
export async function runResult(result: SearchResult): Promise<boolean> {
  const place = keyPlace();
  const provider = place.providers.find((p) => p.key === result.provider);
  const sign = provider?.plugin.name ?? result.plugin;
  const workspace = place.workspace;
  const context = paletteContext();
  closePalette();
  if (workspace === null || !provider) return false;
  try {
    if (result.action && "route" in result.action) {
      const to = statusLinkRoute(result.action.route);
      if (to === null) throw new Error(ps("run.badRoute", { plugin: sign }));
      navigate(to);
    } else if (result.action) {
      const id = result.action.command;
      const command = provider.plugin.commands.find((c) => c.id === id);
      if (!command) throw new Error(ps("run.noCommand", { plugin: sign, command: id }));
      await runCommand(workspace, provider.plugin, command, { ...context, args: result.action.args });
    } else {
      await openTarget(workspace, result, sign);
    }
    return true;
  } catch (error) {
    failed(sign, error);
    return false;
  }
}

function settingsTarget(page: string | null, plugin: string | null, anchor: string | null, workspace: string | null): string | null {
  if (page === null) return plugin === null ? null : pluginSettingsHref(plugin, workspace);
  if (!(SETTINGS_PAGE_IDS as readonly string[]).includes(page)) return null;
  return `${settingsHref(page as SettingsPageId, workspace)}${anchor === null ? "" : `#${encodeURIComponent(anchor)}`}`;
}

/** A new conversation holding `text` as its draft, opened: the person reads it and sends it. */
async function ask(workspace: string, text: string): Promise<void> {
  try {
    const id = await createConversation(workspace);
    setDraft(id, text);
    navigate(workspaceHref(workspace, id));
  } catch (error) {
    failed(ps("run.askFailed"), error);
  }
}

/** Runs or opens a row of the search, and notes it in Recent. */
export async function runHit(hit: Hit): Promise<void> {
  const workspace = keyPlace().workspace;
  const context = paletteContext();
  const ref = hit.ref;
  // Recent's Clear: the search stays open, on what is left.
  if (ref.type === "clear-recent") {
    clearPaletteRecent();
    return;
  }
  // Retry: the kind is asked again, the search open; never noted in Recent.
  if (ref.type === "retry") {
    retryPaletteKind(ref.kind);
    return;
  }
  if (ref.type !== "result") closePalette();
  if (ref.type !== "ask") recordRecent(workspace, hit);
  switch (ref.type) {
    case "command": {
      const command = keyPlace().commands.find((c) => `${c.def.owner}.${c.def.id}` === ref.command);
      if (command) {
        await command.run(context, "palette");
        return;
      }
      // Gone since (its plugin removed, or disabled here): said, and Recent forgets it.
      failed(ps("label"), new Error(ps("run.goneCommand", { title: hit.title })));
      dropRecent(workspace, [hit.key]);
      return;
    }
    case "result":
      // Not connected, the result may well open later: it stays.
      if (!(await runResult(ref.result)) && connection.status().kind === "ready") dropRecent(workspace, [hit.key]);
      return;
    case "workspace":
      navigate(nameHref({ kind: "workspace", id: ref.slug, workspace: ref.slug }, currentAddress(), framedWorkspace()));
      return;
    case "conversation":
      navigate(nameHref({ kind: "conversation", id: ref.id, workspace: ref.workspace }, currentAddress(), framedWorkspace()));
      return;
    case "settings": {
      const to = settingsTarget(ref.page, ref.plugin, ref.anchor, workspace);
      if (to !== null) navigate(to);
      return;
    }
    case "ask":
      if (workspace !== null) await ask(workspace, ref.text);
      return;
  }
}
