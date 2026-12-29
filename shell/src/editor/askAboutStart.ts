// `askAboutLines`: the click on "Ask about these lines" with the real effects: the Git plugin's
// `owners` handler, the conversations the shell lists, `conversation.setState` to reopen, the draft
// store, the router. The flow is askAbout.ts. Never sends.

import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { createConversation, messageOf, setConversationState, topics } from "../state/client";
import { draftOf, setDraft } from "../state/drafts";
import { preparedHref } from "../state/preparedFlow";
import { requestComposerFocus } from "../state/preparedNotes";
import { callPlugin } from "../state/plugins";
import { navigate, route, withConversation, workspaceParam } from "../state/router";
import { toasts } from "../state/toasts";
import { askAbout, type AskDeps, type AskedLines } from "./askAbout";

/** The plugin whose `owners` handler names who wrote lines. */
const GIT_PLUGIN = "git";
/** How long to wait for the conversations' first snapshot, if no view holds it yet. */
const LIST_WAIT_MS = 3000;
const owner = {};

/** The listed conversations: held now, or subscribed to for a moment. */
async function listedConversations(): Promise<ConversationsSnapshot | undefined> {
  const held = topics.acquire<ConversationsSnapshot>("conversations");
  try {
    const until = Date.now() + LIST_WAIT_MS;
    while (held.state.data === undefined && held.state.status !== "error" && Date.now() < until) {
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    return held.state.data;
  } finally {
    held.release();
  }
}

/**
 * Opens a conversation about `lines` of `workspace` (see askAbout.ts), in this window's panel, the
 * prompt in its composer; `folder`: the worktree the lines are read in, null for the main checkout.
 * A failure is said in a toast.
 */
export async function askAboutLines(lines: AskedLines, workspace: string, folder: string | null): Promise<void> {
  try {
    const list = await listedConversations();
    const deps: AskDeps = {
      owners: (args) => callPlugin(workspace, GIT_PLUGIN, "owners", args),
      listed: (id) => {
        const c = list?.conversations[id];
        return c === undefined || c === null ? undefined : { workspace: c.workspace, state: c.state };
      },
      reopen: (id) => setConversationState(id, "your-turn"),
      create: (ws) => createConversation(ws),
      draftOf,
      setDraft,
      open: (conversation, ws) => {
        requestComposerFocus(conversation);
        navigate(preparedHref(route(), conversation, ws, withConversation, workspaceParam()));
      },
    };
    await askAbout(lines, workspace, folder, deps);
  } catch (error) {
    toasts.pushView(owner, "prepared", "Papote", { text: messageOf(error), tone: "danger", cause: messageOf(error) }, null);
  }
}
