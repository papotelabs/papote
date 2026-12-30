// The display names of the agents a card's words speak of. The asker (AskerContext): the agent that
// asked it, for what is past ("asked by …", "Why … proposes it"). The next agent (NextAgentContext):
// the one that reads the answer when the turn goes on, for what is to come ("… is told so if you
// resume", "Reason, told to …"); the person may have changed the conversation's agent since the card
// was asked. The conversation view provides both; a card drawn outside any conversation reads the
// fallback, "the Assistant", and where no next agent is provided it is the asker.

import { createContext, useContext, type Accessor } from "solid-js";
import { agentOrAssistant } from "../../state/conversationStrings";

export const AskerContext = createContext<Accessor<string | null>>(() => null);

/** The agent that reads a card's answer when its turn goes on; absent: the asker. */
export const NextAgentContext = createContext<Accessor<string | null> | undefined>(undefined);

/** The agent that asked, for a card's words about the past: else "the Assistant". */
export function useAskerName(): Accessor<string> {
  const agent = useContext(AskerContext);
  return () => agentOrAssistant(agent());
}

/** The agent that reads the answer, for a card's words about what comes next: else the asker's name. */
export function useNextAgentName(): Accessor<string> {
  const next = useContext(NextAgentContext);
  const asker = useAskerName();
  return next === undefined ? asker : () => agentOrAssistant(next());
}
