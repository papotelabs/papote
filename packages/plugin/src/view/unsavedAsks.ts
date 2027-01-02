// A view's side of `unsavedDocuments()` and `forgetUnsavedDocument()` (editor.ts): the asks about
// its documents holding unsaved edits, answered by the shell as a `call` is. Neither rejects but
// with `disposed`: a refusal, or no answer within UNSAVED_DOCUMENTS_WAIT_MS (a shell older than
// the ask never answers), gives an empty list or resolves all the same.

import { readUnsavedDocuments, UNSAVED_DOC_ID_MAX, UNSAVED_DOCUMENTS_WAIT_MS, type UnsavedDocument } from "../editor.js";
import type { WorkerMessage } from "../protocol.js";
import { CallError } from "./viewTypes.js";

export interface UnsavedAsks {
  list(): Promise<UnsavedDocument[]>;
  forget(doc: string): Promise<void>;
}

/** `request` sends a message the shell answers with a `result` of its id; resolves with its value. */
export function createUnsavedAsks(request: (make: (id: number) => WorkerMessage) => Promise<unknown>): UnsavedAsks {
  /** The answer's value; null for a refusal or no answer in time. Rejects only with `disposed`. */
  async function ask(make: (id: number) => WorkerMessage): Promise<unknown> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const asked = request(make).catch((e: unknown) => {
      if (e instanceof CallError && e.code === "disposed") throw e;
      return null;
    });
    const late = new Promise<null>((resolve) => { timer = setTimeout(() => { resolve(null); }, UNSAVED_DOCUMENTS_WAIT_MS); });
    try {
      return await Promise.race([asked, late]);
    } finally {
      clearTimeout(timer);
    }
  }
  return {
    async list() {
      return readUnsavedDocuments(await ask((id) => ({ t: "unsaved-docs", id })));
    },
    async forget(doc) {
      if (typeof doc !== "string" || doc === "" || doc.length > UNSAVED_DOC_ID_MAX) return;
      await ask((id) => ({ t: "unsaved-forget", id, doc }));
    },
  };
}
