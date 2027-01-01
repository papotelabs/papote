// A press that asks the backend: the answer, or the failure told in a toast (never red text in
// the layout) and null. Every failure told is one sentence, ended with its full stop.

import { sentence } from "@papote/plugin/provider";
import { call, fail, reason, type FailOptions } from "@papote/plugin/view";

/** Tells `text` as a failure, a sentence. */
export const tell = (text: string, options?: FailOptions): string => fail(sentence(text), options);

export async function act<T = unknown>(handler: string, args: Record<string, unknown>, failure: (reason: string) => string): Promise<T | null> {
  try {
    return await call<T>(handler, args);
  } catch (e) {
    tell(failure(reason(e)), { cause: e });
    return null;
  }
}
