// What a Markdown surface draws when its text could not be parsed in time (state/parsedMarkdown.ts):
// a short notice, then the text itself as plain text, wrapped, every character as written (a text
// node: nothing in it is markup).

import { mdt } from "./markdownStrings";

const NOTICE = "m-0 text-sm text-muted italic";
const TEXT = "m-0 whitespace-pre-wrap [overflow-wrap:anywhere]";

export function MarkdownPlain(props: { reason: "timeout" | "error"; text: string }) {
  return (
    <>
      <p class={NOTICE} role="note" data-md-plain={props.reason}>{mdt(props.reason === "timeout" ? "plain.timeout" : "plain.error")}</p>
      <div class={TEXT}>{props.text}</div>
    </>
  );
}
