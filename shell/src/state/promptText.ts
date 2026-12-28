// The exact text a reply's model call was sent, opened from its Instructions popover
// (ui/dock/PromptSourcesButton.tsx): one instruction file as it was read then, or the whole
// instruction set. Papote keeps these texts by fingerprint (`conversation.promptText`, null for a
// reply made before it kept them); the Files plugin shows one read-only in its tab once it was
// handed it (`sent.keep`, the null too, so the tab says none was kept), at
// `/w/<ws>/files?sent=<fingerprint>&name=<file>&at=<ms>` (plugins/files/views/sent.ts). So the
// order is: read, keep, then go. Without the Files plugin added to the workspace nothing shows the
// text, and the popover offers no button (`sentTab`). A failed call is said in a toast.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { pluginTabs } from "../plugins/slots";
import { connection, messageOf } from "./client";
import { tabHref, type PluginQuery } from "./pluginAddress";
import { pst } from "./promptStrings";
import { currentAddress, currentSearch, navigate } from "./router";
import { keepConversation } from "./routes";
import { toasts } from "./toasts";
import { FILES_PLUGIN } from "./workspaceImages";

/** The Files plugin's handler that takes a text to show: `{ fingerprint, text }`, `text` null when Papote kept none. */
export const KEEP_HANDLER = "sent.keep";

const owner = {};

/** One text sent: which conversation's reply names it, and what the Files tab says of it. */
export interface SentText {
  workspace: string;
  conversation: string;
  /** The file's fingerprint, or the whole instruction set's. */
  fingerprint: string;
  /** The instruction file's path as the popover shows it; null for the whole instruction set. */
  name: string | null;
  /** When the reply it was sent for was made (ms). */
  at: number;
}

/**
 * The address part of the tab that shows a text sent: the first tab of the plugin with the id
 * `files`, added to the workspace (the plugin `sent.keep` is called on, whoever owns `file:`
 * links). null when it is not added (or lends no tab): nothing would show the text.
 */
export function sentTab(snapshot: PluginsSnapshot | undefined): string | null {
  const tab = pluginTabs(snapshot, null).find((t) => t.plugin.id === FILES_PLUGIN && t.plugin.added !== null);
  return tab?.segment ?? null;
}

/** Where `sent` is shown, in the tab at `segment`: `name` left out for the whole instruction set. */
export function sentHref(segment: string, sent: SentText): string {
  const query: PluginQuery = { sent: sent.fingerprint, ...(sent.name === null ? {} : { name: sent.name }), at: String(Math.trunc(sent.at)) };
  return tabHref(sent.workspace, segment, [], query);
}

/**
 * Opens `sent` in the tab at `segment` (`sentTab`): reads its text, hands it to Files (a null one
 * too), then goes there, the open conversation kept. A failed call is said in a toast and nothing
 * moves; never throws. A person who went elsewhere while the calls ran stays where they are: the
 * text is kept in Files all the same, but the address they were at is not the one to leave from
 * (another workspace's conversation would follow them into this one's Files tab).
 */
export async function openSentText(sent: SentText, segment: string): Promise<void> {
  const from = currentAddress();
  try {
    const { text } = await connection.request("conversation.promptText", { conversation: sent.conversation, fingerprint: sent.fingerprint });
    await connection.request("plugin.call", { workspace: sent.workspace, plugin: FILES_PLUGIN, handler: KEEP_HANDLER, args: { fingerprint: sent.fingerprint, text } });
  } catch (error) {
    toasts.pushView(owner, `sent:${sent.fingerprint}`, pst("toast.from"), { text: pst("see.failed", { message: messageOf(error) }), tone: "danger", cause: messageOf(error) }, null);
    return;
  }
  if (currentAddress() !== from) return;
  navigate(keepConversation(sentHref(segment, sent), currentSearch()));
}
