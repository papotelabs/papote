// Whether an address points at the person's own computer or network: what a link written on another
// machine (a remote server's message, wiki page or plugin text) must never open, and a plugin's
// frame never show, for it would reach a program of this computer or of its network, not what its
// author meant (state/external.ts, plugins/frameOrigin.ts). Pure: the address in, a boolean out.
// Only the address as written is read: a public name that resolves to such an address is not seen here.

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

/** The numbers of the `:`-separated hex groups of `text` (none for an empty text); null when one is no group. */
function groupsOf(text: string): number[] | null {
  if (text === "") return [];
  const out: number[] = [];
  for (const part of text.split(":")) {
    if (!/^[0-9a-f]{1,4}$/.test(part)) return null;
    out.push(Number.parseInt(part, 16));
  }
  return out;
}

/** The eight groups of `host` when it is an IPv6 address as the URL parser writes it (hex groups, at most one `::`, no dotted tail), else null. */
export function ipv6Of(host: string): number[] | null {
  const halves = host.split("::");
  if (halves.length > 2) return null;
  const head = groupsOf(halves[0] ?? "");
  const tail = halves.length === 2 ? groupsOf(halves[1] ?? "") : [];
  if (head === null || tail === null) return null;
  const missing = 8 - head.length - tail.length;
  if (halves.length === 2 ? missing < 1 : missing !== 0) return null;
  return [...head, ...new Array<number>(missing).fill(0), ...tail];
}

/** This computer (127/8, 0/8) or a network of its own: 10/8, 172.16/12, 192.168/16, link-local 169.254/16, shared 100.64/10. */
function localIpv4(ip: readonly number[]): boolean {
  const [a = 0, b = 0] = ip;
  if (a === 127 || a === 10 || a === 0) return true;
  if (a === 172) return b >= 16 && b <= 31;
  if (a === 100) return b >= 64 && b <= 127;
  return (a === 192 && b === 168) || (a === 169 && b === 254);
}

/**
 * `::1` and `::`, unique local `fc00::/7`, link-local `fe80::/10`, site-local `fec0::/10`, and an
 * IPv4 address carried in IPv6, judged as IPv4: mapped (`::ffff:127.0.0.1`), IPv4-compatible
 * (`::7f00:1`) or behind the NAT64 prefix (`64:ff9b::/96`).
 */
function localIpv6(groups: readonly number[]): boolean {
  const [a = 0, b = 0, , , , f = 0, high = 0, low = 0] = groups;
  const carried = [high >> 8, high & 0xff, low >> 8, low & 0xff];
  const zeros = groups.slice(0, 5).every((g) => g === 0);
  if (zeros && f === 0) return (high === 0 && low <= 1) || localIpv4(carried);
  if (zeros && f === 0xffff) return localIpv4(carried);
  if (a === 0x64 && b === 0xff9b && groups.slice(2, 6).every((g) => g === 0)) return localIpv4(carried);
  return (a & 0xfe00) === 0xfc00 || (a & 0xffc0) === 0xfe80 || (a & 0xffc0) === 0xfec0;
}

/** A name only this computer or its network resolves: `localhost`, one label (`printer`, `nas`), or under `.localhost`, `.local` (mDNS) or `.home.arpa`. */
function localName(host: string): boolean {
  if (host === "localhost" || !host.includes(".")) return true;
  return host.endsWith(".localhost") || host.endsWith(".local") || host.endsWith(".home.arpa");
}

/**
 * Whether the `http:` or `https:` address `href` points at this computer or its network: a local
 * name ({@link localName}), an IPv4 address of {@link localIpv4} or an IPv6 one of {@link localIpv6}.
 * Any other scheme, or something that is no address, is false: the callers' own checks refuse those.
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
  if (host.includes(":")) {
    const groups = ipv6Of(host);
    return groups !== null && localIpv6(groups);
  }
  const ip = ipv4Of(host);
  return ip === null ? localName(host) : localIpv4(ip);
}
