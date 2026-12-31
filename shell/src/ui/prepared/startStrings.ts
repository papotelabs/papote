// The words of the Start dialog (wiki: Prepared conversations › Screens › 2 and 2b). English
// catalogue in the pattern of catalog.ts (the shell has no i18n layer yet).

import { catalogue } from "../../state/catalog";

const EN = {
  /** Test start's title: the same dialog, which sends nothing. */
  "title.test": "Test start: {title}",
  "intro": "Fill in what this prepared conversation asks for.",
  "intro.none": "This prepared conversation asks for nothing.",
  "test.note": "Test start sends nothing: it shows what Start would send, with real values.",
  /** The setup badge when the preset sets none. */
  "setup.default": "Workspace defaults",
  "setup.prefix": "Setup:",
  "preview.head": "First message, rendered. Start sends exactly this.",
  "preview.label": "Rendered preview",
  "preview.rendering": "Rendering…",
  "preview.empty": "The message is empty.",
  "legend.label": "Where each value comes from",
  "legend.env": "From your machine (env)",
  "legend.papote": "From Papote or the place",
  "legend.input": "Your input",
  /** Said by a screen reader before a value of the preview. */
  "from.env": "from your machine, {name}:",
  "from.papote": "from Papote, {name}:",
  "from.fact": "from the place, {name}:",
  "from.input": "your input, {name}:",
  "env.undefined": "env.{name}: undefined",
  "warn.head.one": "Start sends this message now, with 1 value from your machine",
  "warn.head.other": "Start sends this message now, with {count} values from your machine",
  "warn.goes.one": "{values} goes to {to}.",
  "warn.goes.other": "{values} go to {to}.",
  "warn.only": "Only the variables the template names are read; nothing else from your environment leaves it.",
  "warn.value": "{name} = {value}",
  /** A value the message holds but no part shows as it is (filtered, joined). */
  "warn.used": "{name} (its value is used in the message)",
  /** Where the message goes when the preset names no model, provider or agent. */
  "to.default": "the workspace's default model",
  "env.missing": "{name} is not set on this machine",
  "env.missingAt": "Line {line} of the template uses {{ env.{name} }}. A missing variable is an error, never an empty string.",
  "env.missingNoLine": "The template uses {{ env.{name} }}. A missing variable is an error, never an empty string.",
  "env.once": "Use this value for this start only",
  "env.hint": "Or set the variable and restart Papote. The author can also write {{ env.{name} | default(\"unknown\") }} to allow it to be unset.",
  "off.env": "Start is off until the variable has a value.",
  "off.inputs": "Start is off until {names} has a value.",
  "error.line": "Line {line}: {message}",
  "retry": "Retry",
  "unknown": "The connection was lost while starting: the message may have been sent. Look in the conversation list.",
  "changed": "The message changed since the preview: check it, then start again. Nothing was sent.",
  "edit": "Edit this prepared conversation",
  "cancel": "Cancel",
  "close": "Close",
  "start": "Start and send",
  "starting": "Starting…",
  "required": "{label} (required)",
  "list.label": "{label} (one per line)",
  "choose": "Choose…",
} as const;

export type StartStringKey = keyof typeof EN;

export const sdt = catalogue<StartStringKey>(EN);
