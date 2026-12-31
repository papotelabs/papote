// "Tools…" of a conversation's ⋯ menu, its header's and its row's right-click menu (mockup:
// pame/Proposal 5, drawing 3): the tools it has and those it lacks, with Add, Remove and where a
// change goes (ToolsSection.tsx), in a dialog of their own. It used to be the agent chip panel's
// last entry; it is a setting of the conversation, not of its next turn.

import type { Conversation } from "@bindings/Conversation";
import { Show, createUniqueId } from "solid-js";
import { dmt } from "../../state/dockMenuStrings";
import { Button, Dialog, DialogFooter } from "../lib";
import { ToolsList } from "./ToolsSection";

export function ToolsDialog(props: { open: boolean; conversation: Conversation; onClose: () => void }) {
  const id = `tools-${createUniqueId()}`;
  return (
    <Dialog open={props.open} title={dmt("tools.title")} size="wide" data-dialog="conversation-tools" onClose={() => { props.onClose(); }}>
      {/* Listed while open only: each opening reads the tools again. */}
      <Show when={props.open}>
        <ToolsList id={id} conversation={props.conversation} />
      </Show>
      <DialogFooter>
        <Button data-action="close-tools" onPress={() => { props.onClose(); }}>{dmt("tools.close")}</Button>
      </DialogFooter>
    </Dialog>
  );
}
