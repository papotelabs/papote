// What an open conversation shows in place of its controls when it is a hidden automated run
// (`automation` in its header; wiki: Automated notes, "Conversation links"): a banner naming the
// note, the plugin and the time under the head, and the agent and model as words where the agent
// chip stands. ConversationView leaves out the composer, Stop and the ⋯ menu for it: the engine
// takes no message and no change of state on such a conversation.

import type { AutomationTag } from "@bindings/AutomationTag";
import type { Conversation } from "@bindings/Conversation";
import { runBanner } from "../../state/automatedRun";
import { choices } from "../../state/choices";
import { cvt } from "../../state/conversationStrings";
import { agentLabel, modelLabel } from "../../state/pame";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import * as L from "./look";

/** "Automated run of the note Markets on Dashboard, 13 Dec 07:30", under the conversation's head. */
export function RunBanner(props: { conversation: Conversation; run: AutomationTag }) {
  const plugins = usePlugins(() => props.conversation.workspace);
  return (
    <p class={L.RUN_BANNER} role="note" aria-label={cvt("run.label")} data-automated-run={props.run.plugin} data-automation-key={props.run.key}>
      {runBanner(props.conversation, nameIn(plugins().data, props.run.plugin))}
    </p>
  );
}

/** The run's agent and model, as words: nothing of a finished run can be chosen again. */
export function RunAgent(props: { conversation: Conversation }) {
  return (
    <span class="min-inline-0 truncate" data-run-agent={props.conversation.agent}>
      {agentLabel(props.conversation.agent, choices.options?.agents)} · {modelLabel(choices.options, props.conversation.provider, props.conversation.model)}
    </span>
  );
}
