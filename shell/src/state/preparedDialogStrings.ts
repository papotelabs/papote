// The words of the Start dialog (wiki: Prepared conversations › Screens › 2, 2b). English
// catalogue in the pattern of preparedStrings.ts until the shell has an i18n layer.

import { fill } from "./catalog";

const EN = {
  "fill": "Fill in what this prepared conversation asks for.",
  "fill.none": "This prepared conversation asks for nothing: check the message, then start.",
  "list.label": "{label} (one per line)",
  "choice.none": "—",
  "preview.head": "First message, rendered. Start sends exactly this.",
  "preview.label": "Rendered preview",
  "preview.pending": "Rendering…",
  "preview.empty": "Fill in the required inputs to see the message.",
  "preview.legend": "Blue: from your machine (env). Grey: from Papote or the place. Green: your input. The blocks are already resolved.",
  "source.env": "from your machine",
  "source.papote": "from Papote or the place",
  "source.input": "your input",
  "error.title": "The template does not render",
  "error.line": "Line {line}: {message}",
  "error.socket": "Could not ask Papote to render it: {message}",
  "env.missing.title": "{name} is not set on this machine",
  "env.missing.text": "A missing variable is an error, never an empty string. Type a value for this start only (it is not stored), or set the variable and restart Papote.",
  "env.oneoff": "Use this value for this start only",
  "env.oneoff.used": "{name} is given for this start only: it is not stored.",
  "send.one": "Start sends this message now, with 1 value from your machine",
  "send.many": "Start sends this message now, with {count} values from your machine",
  "send.text": "{names} goes to {model}. Only the variables the template names are read; nothing else from your environment leaves it.",
  "send.model": "the model",
  "send.plain": "Start sends this message now.",
  "test": "Test start: nothing is sent. This is the dialog a start shows, with real values.",
  "start": "Start and send ↵",
  "starting": "Starting…",
  "cancel": "Cancel",
  "close": "Close",
  "edit": "Edit this prepared conversation",
  "start.failed": "Not started: {message}",
} as const;

export type StartStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function pds(key: StartStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
