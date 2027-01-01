// What the Browser tab refuses at once, before any call: text that can never open (the backend's
// `view_call` opens only http, https and about:blank; an address with no scheme gets https://).
// Pure, tested in test/typedAddress.test.ts.

import type { Key } from "./strings.ts";

/** The schemes that are never a host (`javascript:1`, `file:/x`): refused even without `//`. */
const NON_HOST_SCHEMES = new Set(["javascript", "data", "file", "blob", "view-source", "chrome", "about"]);

/**
 * Whether typed `text` may carry a user part (`user@`, `user:pw@`), a query or a fragment, where a
 * credential or a token may sit: any `@`, `?` or `#`, whether or not the text would open (a pasted
 * address with a space in its query is refused, yet holds its query). Such text is never kept on disk.
 */
export function holdsCredential(text: string): boolean {
  return /[@?#]/.test(text);
}

/**
 * The strings.ts key of why the typed `address` can never open, or `null` when it may be tried.
 * Mirrors the backend: a scheme counts when followed by `://` (then only http and https open);
 * `localhost:1` and `example.com:8080` are host:port, not schemes.
 */
export function addressRefusal(address: string): Extract<Key, "addrNotAddress" | "addrScheme"> | null {
  const text = address.trim();
  if (text === "" || text.toLowerCase() === "about:blank") return null;
  if (/\s/.test(text)) return "addrNotAddress";
  const slashed = /^([a-z][a-z0-9+.-]*):\/\//i.exec(text);
  if (slashed) return /^https?$/i.test(slashed[1] ?? "") ? null : "addrScheme";
  const bare = /^([a-z][a-z0-9+.-]*):/i.exec(text);
  return bare && NON_HOST_SCHEMES.has((bare[1] ?? "").toLowerCase()) ? "addrScheme" : null;
}
