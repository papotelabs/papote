// Learning from conversations (wiki: Learning from conversations): the teacher's estimate before
// it runs, and its start on the conversations the person selected.

import type { ConversationLearnParams } from "@bindings/ConversationLearnParams";
import type { ConversationLearnResult } from "@bindings/ConversationLearnResult";
import type { LearnEstimate } from "@bindings/LearnEstimate";

export interface LearnMethods {
  /** The model the teacher would run on and about how much it would read and cost. Runs nothing. */
  "conversation.learnEstimate": { params: ConversationLearnParams; result: LearnEstimate };
  /** Starts the teacher in a new conversation tagged `learning`; `-32002` while a selected one runs or waits on a card. */
  "conversation.learn": { params: ConversationLearnParams; result: ConversationLearnResult };
}
