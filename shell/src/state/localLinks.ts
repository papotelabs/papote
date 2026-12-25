// Whether a link points at the person's own computer or network: what a link written on another
// machine (a remote server's message, wiki page or plugin text) must never open, for it would reach
// a program of this computer or of its network, not what its author meant (state/external.ts).
// Pure: the address in, a boolean out.

/** The four numbers of `host` when it is a dotted IPv4 address, else null. The URL parser has already turned `0x7f.1` or `2130706433` into this form. */
function ipv4Of(host: string): number[] | null {
  const parts = host.split(".");
  if (parts.length !== 4) return null;
  const numbers: number[] = [];
  for (const part of parts) {
    if (part === "" || part.length > 3) return null;
    for (const c of part) if (c < "0" || c > "9") return null;
    const n = Number(part);
    if (n > 255) return null;
    numbers.push(n);
  }
  return numbers;
}

/**
 * Whether the `http:` or `https:` address `href` points at this computer or its network: `localhost`
 * (and `*.localhost`), 127.0.0.0/8, `[::1]`, 10/8, 172.16/12, 192.168/16, 169.254/16, or a host name
 * of one label (`printer`, `nas`: a name only a local network resolves). Any other scheme, or
 * something that is no address, is false: the callers' own checks refuse those.
 */
export function pointsAtThisComputer(href: string): boolean {
  let url: URL;
  try {
    url = new URL(href);
  } catch {
    return false;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return false;
  let host = url.hostname.toLowerCase();
  if (host.startsWith("[") && host.endsWith("]")) host = host.slice(1, -1);
  if (host.endsWith(".")) host = host.slice(0, -1);
  if (host === "") return false;
  if (host === "::1" || host === "localhost" || host.endsWith(".localhost")) return true;
  if (host.includes(":")) return false; // another IPv6 address
  const ip = ipv4Of(host);
  if (ip === null) return !host.includes("."); // a single-label name
  const [a = 0, b = 0] = ip;
  return a === 127 || a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168) || (a === 169 && b === 254);
}
