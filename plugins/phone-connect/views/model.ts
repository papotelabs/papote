// What the server answers to `phone.pairing`, `phone.enable` and `phone.disable`, checked at the
// edge (`readPairing`), and the few facts the views draw from it. The `url` holds the access key
// (`<origin>/#key=<hex>`): only the QR code carries it; `originOf` is what is ever written as text.

/** How the server is reached from a phone: its own LAN listener, or a remote backend's address. */
export type PairingMode = "lan" | "remote";

/** The server's phone pairing, as `phone.pairing` answers it. */
export interface Pairing {
  /** Whether pairing can work at all here. */
  available: boolean;
  /** Why not, when it cannot. */
  reason: string | null;
  mode: PairingMode;
  /** Whether the LAN listener is on (always true for a remote backend). */
  enabled: boolean;
  /** `<origin>/#key=<hex>`: holds the access key. Never shown as text, never logged. */
  url: string | null;
  /** The listener's self-signed certificate, SHA-256 as hex pairs. */
  fingerprint: string | null;
  /** The addresses the listener is reachable at. */
  addresses: string[];
}

function text(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

/** The answer as a {@link Pairing}, or null when it is not what the contract says. */
export function readPairing(value: unknown): Pairing | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  if (typeof v.available !== "boolean" || typeof v.enabled !== "boolean") return null;
  if (v.mode !== "lan" && v.mode !== "remote") return null;
  const addresses = Array.isArray(v.addresses) ? v.addresses.filter((a): a is string => typeof a === "string" && a !== "") : [];
  return {
    available: v.available,
    reason: text(v.reason),
    mode: v.mode,
    enabled: v.enabled,
    url: text(v.url),
    fingerprint: text(v.fingerprint),
    addresses,
  };
}

/** The address without its fragment: safe to write as text, it carries no key. */
export function originOf(url: string): string {
  const at = url.indexOf("#");
  return at < 0 ? url : url.slice(0, at);
}

/** Whether an unavailable pairing is the Remote backend flag's doing, so the view can point to the setting. */
export function isFlagReason(reason: string | null): boolean {
  return reason !== null && /remote backend|experimental/i.test(reason);
}

/** Whether the QR code can be drawn: on, with an address. */
export function hasCode(p: Pairing): boolean {
  return p.available && p.enabled && p.url !== null;
}
