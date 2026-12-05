// The saved text of a file, for a rendered Markdown document (filePane.ts): the editor keeps its
// buffer in the shell, so the pane asks the backend for the file as on disk.

import { call } from "@papote/plugin/view";

import { isObject } from "./util.ts";

const record = (v: unknown) => (isObject(v) ? v : null);

/**
 * The saved text of `path`, as the editor loads it: `editor.open` sends a file of up to 512 KiB
 * whole; a larger one comes from one `editor.read` (at most 1 MiB), which `ui-markdown` cuts at
 * its own 512 KiB, saying so. Throws `binary` for a file that turned binary.
 */
export async function savedText(path: string): Promise<string> {
  const opened = record(await call<unknown>("editor.open", { path }));
  if (!opened) throw new Error("the backend answered something else");
  if (opened.binary === true) throw new Error("binary");
  if (typeof opened.text === "string") return opened.text;
  if (typeof opened.version !== "string" || typeof opened.lines !== "number") throw new Error("the backend answered something else");
  const part = record(await call<unknown>("editor.read", { path, version: opened.version, from: 1, to: opened.lines }));
  if (typeof part?.text !== "string") throw new Error("the backend answered something else");
  return part.text;
}
