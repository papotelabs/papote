// The right-click menus the conversation side declares on more than one element (dockMenus.ts
// holds their items): a command the agent ran, on its step (CommandStep.tsx) and in its output
// viewer (OutputViewer.tsx); the agent, on its chip (AgentChip.tsx) and in its panel (AgentPanel.tsx).

import { agentsOf } from "../../state/choices";
import { commandLine } from "../../state/command";
import { agentLabel } from "../../state/pame";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { commandEntries, nameEntries } from "./dockMenus";
import { copyOutput } from "./menuCopies";

/** What the menu reads as it opens: the command, its saved output, and whether the viewer is open. */
export interface CommandFacts {
  conversation: string;
  output: string;
  argv: readonly string[];
  open: boolean;
}

/** Declares `el`'s menu; `toggle` shows or hides the viewer. */
export function commandMenu(el: HTMLElement, facts: () => CommandFacts, toggle: () => void): void {
  contextMenu(el, () => {
    const f = facts();
    const command = commandLine(f.argv);
    return commandEntries({ command, open: f.open }, {
      copyCommand: () => { void copyText(command); },
      copyOutput: () => { void copyOutput(f.conversation, f.output); },
      toggle,
    });
  });
}

/** Declares `el`'s menu: Copy name, the agent's name as the chip shows it, among `workspace`'s agents. */
export function agentMenu(el: HTMLElement, agent: () => string, workspace: () => string | null = () => null): void {
  contextMenu(el, () => nameEntries(agentLabel(agent(), agentsOf(workspace())), (t) => { void copyText(t); }));
}
