// Copy link, Copy id and Copy link to message of a conversation (its row's menu, its header's, a
// message's): nothing on the screen changes when they work, so a toast says what was copied, as
// the workspace's Copy link does (ui/workspace/WorkspaceMenu.tsx). A refusal is said by `copyText`
// (ui/lib/textMenu.ts), and nothing more here.

import { titleOrUntitled } from "../../state/conversationStrings";
import { dmt } from "../../state/dockMenuStrings";
import { toasts } from "../../state/toasts";
import { copyText } from "../lib/textMenu";
import type { Copied, Copy } from "./dockMenus";

/** What signs the shell's own toasts. */
const FROM = "Papote";
const owner = {};

/** Copies `text`, then says in a toast what of the conversation titled `title` it was. */
export async function copyOfConversation(text: string, copied: Copied, title: string): Promise<void> {
  if (!(await copyText(text))) return;
  toasts.pushView(owner, "copied", FROM, { text: dmt(`copied.${copied}`, { title: titleOrUntitled(title) }), tone: "success" }, null);
}

/**
 * A conversation menu's `copy`: an item that names what it copied (its link, its id, a message's
 * link) is said in a toast once it worked; any other (a message's text, a tag) copies quietly.
 */
export function conversationCopy(title: () => string): Copy {
  return (text, copied) => {
    void (copied === undefined ? copyText(text) : copyOfConversation(text, copied, title()));
  };
}
