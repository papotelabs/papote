// The saved text of a file, for a rendered Markdown document (filePane.ts): the editor keeps its
// buffer in the shell, so the pane asks the backend for the file as on disk. A text a reply was
// sent (sent.ts) is read the same way, from the backend's `sent.*` by its fingerprint.

import { call as sdkCall } from "@papote/plugin/view";
import { call } from "./root.ts";
import { SENT_SOURCE, fingerprintOf, isSent } from "./sent.ts";
import { isObject } from "./util.ts";

const record = (v: unknown) => (isObject(v) ? v : null);

/** A source's handler (`open`, `read`), called with its arguments. */
type Ask = (handler: "open" | "read", args: Record<string, unknown>) => Promise<unknown>;

/**
 * The saved text of `path`, as the editor loads it: `editor.open` sends a file of up to 512 KiB
 * whole; a larger one comes from one `editor.read` (at most 1 MiB), which `ui-markdown` cuts at
 * its own 512 KiB, saying so. Throws `binary` for a file that turned binary.
 */
export function savedText(path: string): Promise<string> {
  // A text sent belongs to no root: its calls name no folder.
  if (isSent(path)) return textFrom((handler, args) => sdkCall<unknown>(`${SENT_SOURCE}.${handler}`, args), fingerprintOf(path));
  return textFrom((handler, args) => call<unknown>(`editor.${handler}`, args), path);
}

async function textFrom(ask: Ask, path: string): Promise<string> {
  const opened = record(await ask("open", { path }));
  if (!opened) throw new Error("the backend answered something else");
  if (opened.binary === true) throw new Error("binary");
  if (typeof opened.text === "string") return opened.text;
  if (typeof opened.version !== "string" || typeof opened.lines !== "number") throw new Error("the backend answered something else");
  const part = record(await ask("read", { path, version: opened.version, from: 1, to: opened.lines }));
  if (typeof part?.text !== "string") throw new Error("the backend answered something else");
  return part.text;
}
