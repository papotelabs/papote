// Whether a view's `ui-frame` (or a page view's `ctx.frame`) may embed its `src`, and with which
// iframe attributes (wiki: Plugin sandbox › ui-frame and frames). Pure: the element is made by frameElement.ts.
//
// - The origin must be `http:` or `https:`, never Papote's own window's (`location.origin`), the
//   app's `papote-frame` loader (plugins/frameHost.ts) or its IPC host, and granted: in the grant's
//   `permissions.embed`, exactly or with `:*` for any port. Every plugin alike, power or not.
// - A plugin that is not power gets a sandboxed frame (its own origin, scripts, forms, popups); a
//   power plugin's frame gets the same unless it asks less (`sandbox: true` is the plain one),
//   with popups, dialogs and downloads too. No frame ever gets top navigation.
// - `allow` is what the view asks for, kept to the features the manifest's `frames` gives the origin.
// - With a remote server, never an address of this computer or its network (state/localLinks.ts).

import type { FrameEntry } from "@bindings/FrameEntry";
import type { PluginView } from "@bindings/PluginView";
import { FRAME_HEIGHT } from "@papote/plugin";
import { pointsAtThisComputer } from "../state/localLinks";
import { pageCodeAllowed } from "../state/pageCode";
import { serverIsRemote } from "../state/remoteServer";

/** What the frame of a plugin that is not power may do: it keeps its own (cross-site) origin. */
export const FRAME_SANDBOX = "allow-scripts allow-forms allow-popups allow-same-origin";

/**
 * A power plugin's frame that did not ask for the plain sandbox: what embedded sites usually need
 * (popups that open unrestricted, dialogs, downloads, fullscreen video) and never top navigation,
 * so the page inside cannot send the whole window away.
 */
export const POWER_FRAME_SANDBOX = `${FRAME_SANDBOX} allow-popups-to-escape-sandbox allow-modals allow-downloads allow-presentation`;

/** Hosts a frame never shows, whatever is granted: the app's frame loader and its IPC. */
const NEVER_HOSTS: ReadonlySet<string> = new Set(["papote-frame.localhost", "ipc.localhost"]);

/** What a plugin's grant says of frames. */
export interface FrameGrant {
  /** Whether its grant records `power`. */
  power: boolean;
  /** `permissions.embed`: the origins granted, `https://host[:port]` or `http://host:*`. */
  embed: readonly string[];
  /** The manifest's `frames`, by origin as written. */
  frames: Readonly<Record<string, FrameEntry>>;
}

/**
 * A plugin's frame grant from its view on the plugins topic: nothing granted when it is not added.
 * Where page code is off (a remote server, a browser tab: state/pageCode.ts) no plugin is power
 * here, so every frame is sandboxed as a plugin's that is not power: what the server's snapshot
 * says of `power` cannot lift it.
 */
export function frameGrantOf(plugin: PluginView | undefined): FrameGrant {
  const added = plugin?.added ?? null;
  if (!plugin || added === null) return { power: false, embed: [], frames: {} };
  return { power: added.power && pageCodeAllowed(), embed: added.permissions.embed, frames: plugin.frames };
}

/** What a view asked for, as the props of its node (any type: they come from plugin code). */
export interface FrameRequest {
  src: unknown;
  title: unknown;
  height?: unknown;
  allow?: unknown;
  sandbox?: unknown;
}

/** The iframe to make, or why none is. */
export type FramePlan =
  | {
      ok: true;
      /** The address, as the URL parser wrote it. */
      src: string;
      origin: string;
      title: string;
      /** In rem, within the bounds; null: it fills its box. */
      height: number | null;
      /** The `allow` attribute; empty: none. */
      allow: string;
      /** The `sandbox` attribute; null: none. */
      sandbox: string | null;
    }
  | { ok: false; message: string };

/**
 * Whether `origin` (as `URL.origin` writes it) is granted by one of `embed`: the same origin, or an
 * entry `<scheme>://<host>:*` with that scheme and host and any port.
 */
export function originGranted(origin: string, embed: readonly string[]): boolean {
  return embed.some((entry) => entryMatches(entry, origin));
}

function entryMatches(entry: string, origin: string): boolean {
  if (typeof entry !== "string") return false;
  const wanted = parseOrigin(origin);
  if (!wanted) return false;
  if (entry.endsWith(":*")) {
    const base = parseOrigin(entry.slice(0, -2));
    return base !== null && base.protocol === wanted.protocol && base.hostname === wanted.hostname;
  }
  const exact = parseOrigin(entry);
  return exact !== null && exact.origin === wanted.origin;
}

/** An `http(s)` origin's parts, or null for anything else (a path, a query, a user, another scheme). */
function parseOrigin(text: string): URL | null {
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  if (url.pathname !== "/" || url.search !== "" || url.hash !== "" || url.username !== "" || url.password !== "") return null;
  return url;
}

/**
 * Checks a frame's `src` and works out its attributes. `shellOrigin` is the window's own origin
 * (`location.origin`), which a frame may never show. `remote`: whether the server is another
 * machine (state/remoteServer.ts); a frame then never shows this computer or its network, whatever
 * is granted, as a link to them never opens (state/external.ts): the plugin and its grant come from
 * the server, and the frame would load here with no click.
 */
export function planFrame(request: FrameRequest, grant: FrameGrant, shellOrigin: string, remote: boolean = serverIsRemote()): FramePlan {
  if (typeof request.src !== "string" || request.src.trim() === "") return { ok: false, message: "ui-frame: src must be an http: or https: address." };
  let url: URL;
  try {
    url = new URL(request.src);
  } catch {
    return { ok: false, message: "ui-frame: src is not an address." };
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    return { ok: false, message: `ui-frame: only http: and https: pages are embedded, not ${url.protocol}` };
  }
  if (url.origin === shellOrigin) return { ok: false, message: "ui-frame: Papote's own pages are never embedded." };
  if (NEVER_HOSTS.has(url.hostname) || url.hostname.endsWith(".papote-frame.localhost")) {
    return { ok: false, message: "ui-frame: Papote's own pages are never embedded." };
  }
  if (remote && pointsAtThisComputer(url.href)) {
    return { ok: false, message: `ui-frame: ${url.origin} is on this computer or its network, which a frame never shows while Papote's server is another machine.` };
  }
  if (!originGranted(url.origin, grant.embed)) {
    return { ok: false, message: `ui-frame: ${url.origin} is not granted by permissions.embed.` };
  }
  if (typeof request.title !== "string" || request.title.trim() === "") {
    return { ok: false, message: "ui-frame: a title is required, for a screen reader." };
  }
  return {
    ok: true,
    src: url.href,
    origin: url.origin,
    title: request.title,
    height: heightOf(request.height),
    allow: allowOf(request.allow, url.origin, grant.frames).join("; "),
    sandbox: grant.power && request.sandbox !== true ? POWER_FRAME_SANDBOX : FRAME_SANDBOX,
  };
}

/** A height in rem within the bounds; anything else fills its box. */
function heightOf(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isFinite(value)) return null;
  return Math.min(FRAME_HEIGHT.max, Math.max(FRAME_HEIGHT.min, value));
}

/** The features asked for that the manifest's `frames` gives the origin, each once, in the asked order. */
function allowOf(asked: unknown, origin: string, frames: Readonly<Record<string, FrameEntry>>): string[] {
  if (!Array.isArray(asked)) return [];
  const given = new Set<string>();
  for (const key of Object.keys(frames)) {
    if (!entryMatches(key, origin)) continue;
    for (const feature of frames[key]?.allow ?? []) given.add(feature);
  }
  const out: string[] = [];
  for (const feature of asked) {
    if (typeof feature === "string" && given.has(feature) && !out.includes(feature)) out.push(feature);
  }
  return out;
}
