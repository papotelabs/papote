// A plugin's request the Papote sandbox refused because the plugin may not reach the host, told
// apart from any other failure by the runner's words (crates/papote-plugin-runner/src/network.rs:
// `REFUSED`, then why). Two causes: the host is not in the plugin's network grant (never granted,
// or removed), or the person refused it when asked (declined, or blocked). A secret with no value,
// a locked secret store or a refused secret keep their own words: they are not a host to grant.

/** The prefix of the runner's refusals: what follows it says why. */
export const SANDBOX_REFUSED = "refused by the Papote sandbox: ";

/** Why the host was refused: not in the grant, declined when asked, or on the plugin's Blocked list. */
export type SandboxRefusalCause = "not-in-grant" | "not-granted" | "blocked";

/** A request refused because its host is not granted. */
export interface SandboxRefusal {
  cause: SandboxRefusalCause;
  /** The host as the request named it: `status.openai.com`, without the scheme and the port. */
  host: string;
}

const SCHEME_HOST = String.raw`[a-z][a-z0-9+.-]*://(\[[^\]\s]+\]|[^\s/:]+)`;
const NOT_IN_GRANT = new RegExp(String.raw`^${SCHEME_HOST}(?::\d+)? is not in the plugin's network grant`, "i");
const ANSWERED = new RegExp(String.raw`^(blocked by the person|the person declined): network:${SCHEME_HOST}`, "i");

/**
 * The host refusal `text` tells (a backend's failure, a toast's words: the runner's refusal may
 * stand anywhere in it), or null when it tells none: another failure, or a refusal of something
 * else than a host (a secret, a program, a folder).
 */
export function sandboxRefusal(text: string): SandboxRefusal | null {
  const at = text.indexOf(SANDBOX_REFUSED);
  if (at < 0) return null;
  const why = text.slice(at + SANDBOX_REFUSED.length);
  const missing = NOT_IN_GRANT.exec(why);
  if (missing?.[1] !== undefined) return { cause: "not-in-grant", host: missing[1] };
  const answered = ANSWERED.exec(why);
  if (answered?.[1] === undefined || answered[2] === undefined) return null;
  return { cause: answered[1].toLowerCase().startsWith("blocked") ? "blocked" : "not-granted", host: answered[2] };
}
