// The review of a conversation an agent prepared, its task unsent (ui/dock/ReviewPanel.tsx), merged
// into `Methods`: reject it, pick where it works, and set its tags (which any conversation takes).
// Its title is `conversation.rename`'s, its agent, provider, model, effort and approval level
// `conversation.choose`'s.

import type { ConversationDeleteResult } from "@bindings/ConversationDeleteResult";
import type { ConversationRejectParams } from "@bindings/ConversationRejectParams";
import type { ConversationReviewResult } from "@bindings/ConversationReviewResult";
import type { ConversationSetTagsParams } from "@bindings/ConversationSetTagsParams";
import type { ConversationSetWorkPlaceParams } from "@bindings/ConversationSetWorkPlaceParams";

export interface ReviewMethods {
  /** Deletes it as `conversation.delete` does (undone with `conversation.restore` within `undoMs`) and tells its preparer; `-32002` once the task was sent. */
  "conversation.reject": { params: ConversationRejectParams; result: ConversationDeleteResult };
  /** Replaces its tags, normalised (lower case, spaces made `-`), at most 12; `-32002` while a turn runs or waits on a card. */
  "conversation.setTags": { params: ConversationSetTagsParams; result: ConversationReviewResult };
  /** Where it is to work: `shared` needs the preparer to have a folder, `own` a plugin that makes one; `-32002` once the task was sent. */
  "conversation.setWorkPlace": { params: ConversationSetWorkPlaceParams; result: ConversationReviewResult };
}
