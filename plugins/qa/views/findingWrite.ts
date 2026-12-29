// A change to a finding (ignore, restore, mark fixed) the tab asks the backend for, told in toasts.

import { call, reason, tellWrite, toast } from "@papote/plugin/view";
import type { Finding } from "../shared/types.ts";
import type { Key, Strings } from "./strings.ts";

/** Calls the backend's `method`, telling its start when slow and how it ended; answers whether it worked. */
export async function writeFinding(
  s: Strings, method: string, args: Record<string, unknown>, finding: Finding,
  starting: Key, done: Key, failed: Key, id: string,
): Promise<boolean> {
  const telling = tellWrite(id, s.t(starting, { title: finding.title }));
  try {
    await call(method, args);
    const text = s.t(done, { title: finding.title });
    if (!telling.done(text)) toast(text, { id });
    // The backend's `changed` event redraws.
    return true;
  } catch (error) {
    telling.failed(s.t(failed, { title: finding.title, reason: reason(error) }));
    return false;
  }
}
