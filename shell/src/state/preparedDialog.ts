// The Start dialog's open request and its real effects (wiki: Prepared conversations › Screens › 2):
// a preset that asks for something, or names `env.*`, is started from this modal, outside any
// conversation. Opened by a menu, the wand or the New menu (`runPreset`), or by the editor's Test
// start. The form itself is preparedForm.ts.

import { createSignal } from "solid-js";
import { connection, messageOf } from "./client";
import type { StartDeps, StartRequest } from "./preparedForm";
import { preparedHref } from "./preparedFlow";
import { requestComposerFocus } from "./preparedNotes";
import { navigate, route, withConversation, workspaceParam } from "./router";

const [request, setRequest] = createSignal<StartRequest | null>(null);

/** The Start dialog's request; null while it is closed. */
export const startRequest = request;

/** Opens the dialog for `next`. */
export function openStartDialog(next: StartRequest): void {
  setRequest(next);
}

/** Closes the dialog. */
export function closeStartDialog(): void {
  setRequest(null);
}

/** The dialog's effects: the core's render and start, and the router. */
export const startDeps: StartDeps = {
  render: (params) => connection.request("prepared.render", params),
  start: async (params) => (await connection.request("prepared.start", params)).conversation,
  open: (conversation, workspace) => {
    closeStartDialog();
    requestComposerFocus(conversation);
    navigate(preparedHref(route(), conversation, workspace, withConversation, workspaceParam()));
  },
  messageOf,
};
