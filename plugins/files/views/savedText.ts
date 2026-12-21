// The saved text of a file, for a rendered Markdown document (filePane.ts) and for the edits a
// rename or code action makes to other files (editsApply.ts): the editor keeps its buffer in the
// shell, so the view asks the backend for the file as on disk. A text a reply was sent (sent.ts) is
// read the same way, from the backend's `sent.*` by its fingerprint.

import { MAX_MARKDOWN_TEXT } from "@papote/plugin";
import { call as sdkCall } from "@papote/plugin/view";
import { call } from "./root.ts";
import { SENT_SOURCE, fingerprintOf, isSent } from "./sent.ts";
import { isObject } from "./util.ts";

const record = (v: unknown) => (isObject(v) ? v : null);
const BAD_ANSWER = "the backend answered something else";

/** A source's handler (`open`, `read`), called with its arguments. */
type Ask = (handler: "open" | "read", args: Record<string, unknown>) => Promise<unknown>;

/**
 * The saved text of `path`, as the editor loads it: `editor.open` sends a file of up to 512 KiB
 * whole; a larger one comes from `editor.read`, a part of at most 1 MiB after another until its
 * last line. `enough`: stop once the text is longer than that many characters, for a reader that
 * uses no more. Throws `binary` for a file that turned binary, and when the whole text is asked
 * for a file with a line too long for a part (the backend answers only its start).
 */
export function savedText(path: string, enough = Infinity): Promise<string> {
  // A text sent belongs to no root: its calls name no folder.
  if (isSent(path)) return textFrom((handler, args) => sdkCall<unknown>(`${SENT_SOURCE}.${handler}`, args), fingerprintOf(path), enough);
  return textFrom((handler, args) => call<unknown>(`editor.${handler}`, args), path, enough);
}

/**
 * The saved text of `path` for `ui-markdown`: whole, or read until it is longer than what
 * `ui-markdown` draws ({@link MAX_MARKDOWN_TEXT}), which then says that the rest is cut. So a
 * document over one part never loses its end unsaid, and a very large file is not read whole.
 */
export const renderedText = (path: string): Promise<string> => savedText(path, MAX_MARKDOWN_TEXT);

async function textFrom(ask: Ask, path: string, enough: number): Promise<string> {
  const opened = record(await ask("open", { path }));
  if (!opened) throw new Error(BAD_ANSWER);
  if (opened.binary === true) throw new Error("binary");
  if (typeof opened.text === "string") return opened.text;
  const { version, lines } = opened;
  if (typeof version !== "string" || typeof lines !== "number" || !Number.isInteger(lines) || lines < 1) throw new Error(BAD_ANSWER);
  let text = "";
  for (let from = 1; from <= lines && text.length <= enough; ) {
    const part = record(await ask("read", { path, version, from, to: lines }));
    if (typeof part?.text !== "string" || typeof part.to !== "number" || !Number.isInteger(part.to)) throw new Error(BAD_ANSWER);
    if (part.version !== version) throw new Error("the file changed while it was read");
    // A part starts at the line asked and holds one line at least: one that does not would be read for ever.
    if (part.from !== from || part.to < from || part.to > lines) throw new Error(BAD_ANSWER);
    if (typeof part.cut === "number" && enough === Infinity) throw new Error(`line ${part.cut} is too long to read whole`);
    text += from === 1 ? part.text : `\n${part.text}`;
    from = part.to + 1;
  }
  return text;
}
