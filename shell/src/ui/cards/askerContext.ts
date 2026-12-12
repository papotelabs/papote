// The display name of the agent of the conversation a card sits in, for the words of a card that
// speak of "the agent" (a confirmation's "asked by …"). The conversation view provides it; a card
// drawn outside any conversation reads the fallback, "the Assistant".

import { createContext, useContext, type Accessor } from "solid-js";
import { agentOrAssistant } from "../../state/conversationStrings";

export const AskerContext = createContext<Accessor<string | null>>(() => null);

/** The agent's name for a card's words: its conversation's agent, else "the Assistant". */
export function useAskerName(): Accessor<string> {
  const agent = useContext(AskerContext);
  return () => agentOrAssistant(agent());
}
