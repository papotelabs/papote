// The images pasted or dropped into a waiting question card's text boxes: one set of draft images
// per card, a question's images kept under its index. The limit is the message's (8) across the
// whole card, not per question. The images are uploaded as a message's are (`attachment.add`, in
// the card's conversation) and their ids go in each question's answer (questionForm.ts).

import type { AttachmentId } from "@bindings/AttachmentId";
import { createDraftImages, type DraftImage, type DraftImagePorts, type DraftImages, type Source } from "./draftImages";
import { LIMITS } from "./images";

/** The ports of the shell's draft images, the conversation to upload into given apart. */
export type QuestionImagePorts = Omit<DraftImagePorts, "spare">;

export function createQuestionImages(conversation: string, count: number, ports: QuestionImagePorts) {
  const keyOf = (question: number) => String(question);
  const questions = Array.from({ length: count }, (_, i) => i);
  const drafts: DraftImages = createDraftImages({
    ...ports,
    // The draft names a question by its key: the upload goes to the card's conversation.
    add: (params) => ports.add({ ...params, conversation }),
    spare: () => LIMITS.perMessage - questions.reduce((n, q) => n + drafts.imagesOf(keyOf(q)).filter((i) => i.state !== "failed").length, 0),
  });
  return {
    imagesOf: (question: number): readonly DraftImage[] => drafts.imagesOf(keyOf(question)),
    noticeOf: (question: number): string | null => drafts.noticeOf(keyOf(question)),
    /** Takes what a paste or drop brought: only images (anything else is said, as the composer says it). */
    attach: (question: number, blobs: readonly Blob[], source: Source): Promise<void> =>
      drafts.attach(keyOf(question), blobs, source, { ok: true }),
    remove: (question: number, key: string): void => { drafts.remove(keyOf(question), key); },
    /** The ids of a question's ready images, in order. */
    ready: (question: number): AttachmentId[] => drafts.ready(keyOf(question)).map((i) => i.attachment),
    /** An image is still uploading: Submit waits for it. */
    uploading: (): boolean => questions.some((q) => drafts.uploading(keyOf(q))),
  };
}

export type QuestionImages = ReturnType<typeof createQuestionImages>;
