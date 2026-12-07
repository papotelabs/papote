// The copy family (wiki: UI lib gaps › Copy): `ui-copy-button` and `ui-code-block`. A view in a Web
// Worker has no clipboard: it hands the text to the shell as a prop, and the shell writes it when
// the person presses the button (that press is the gesture the browser wants). It needs the plugin's
// grant `host: ["clipboard.write"]`, else the shell does nothing and sends `error` `no-permission`.
// Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in components.ts,
// componentEvents.ts and componentSpecs.ts.

import type { Tone } from "./contract.js";

/** At most this many characters of `text` are copied; the rest is dropped. */
export const COPY_TEXT_MAX = 1_000_000;

/**
 * The props of a `ui-copy-button`.
 *
 * - `text`: what the press puts on the clipboard, as it is (plain text, never markup).
 * - `label`: the button's words (`Copy PID`). Without it the button is an icon alone and
 *   `copyLabel` (default `Copy`) is its accessible name and tooltip.
 * - `copyLabel`: the accessible name; set it in the person's language.
 * - `copiedLabel`: what the button says for about two seconds after a copy (default `Copied`).
 * - `size`, `tone`: as a `ui-button`'s.
 */
export interface CopyButtonProps {
  text: string;
  label?: string;
  copyLabel?: string;
  copiedLabel?: string;
  size?: "small" | "large";
  tone?: Tone;
  disabled?: boolean;
}

/**
 * The props of a `ui-code-block`: `text` in a monospace block, with a copy button in its corner.
 * `language` is a hint for the reader, shown small (`bash`); nothing is highlighted. `wrap` breaks
 * long lines instead of scrolling. `label` names the block for a screen reader. `copyLabel` and
 * `copiedLabel` are the button's, as {@link CopyButtonProps}'s.
 */
export interface CodeBlockProps {
  text: string;
  language?: string;
  label?: string;
  wrap?: boolean;
  copyLabel?: string;
  copiedLabel?: string;
}

/** Why a copy did not happen, in an `error` event. */
export type CopyErrorCode = "no-permission" | "clipboard-failed";

/**
 * The events of both components:
 * - `copied`: the text is on the clipboard.
 * - `error`: it is not. `no-permission`: the plugin's grant lacks `clipboard.write`;
 *   `clipboard-failed`: the browser refused. `message` is the shell's words for it; the shell also
 *   says it in the button's tooltip, so a view need not.
 */
export interface CopyEvents {
  copied: null;
  error: { code: CopyErrorCode; message: string };
}
