// Settings › General › Remote backend (desktop app only): the client side of the app's
// `remote_backend_*` commands (crates/papote-app/src/remote_commands.rs, main window only) and the
// checks the form runs before calling them. The app checks again; these only give the answer
// early. The access key lives in the caller's hands for one `save` call and is never kept here.

import { rbt, type RemoteBackendKey } from "./remoteBackendStrings";
import { tauriBridge, type TauriBridge } from "./tauriBridge";

/** What the app reports: never the access key, only whether one is saved. */
export interface RemoteStatus {
  address: string | null;
  keySet: boolean;
  active: "local" | "saved" | "env" | "broken";
  activeAddress: string | null;
  problem: string | null;
  restartRequired: boolean;
  /** The Remote backend flag as the app reads it now. */
  enabled: boolean;
}

const MAX_ADDRESS = 300;
const KEY_SHAPE = /^[0-9a-f]{32,128}$/;
const PORT = /^[0-9]{1,5}$/;
const HOST = /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*$/i;
const IPV6 = /^\[[0-9a-f:.]+\]$/i;

/** The words' key of what is wrong with `text` as `https://host[:port]`, or null when it is fine. */
export function addressProblem(text: string): RemoteBackendKey | null {
  const value = text.trim();
  if (value === "" || value.length > MAX_ADDRESS) return "error.address.empty";
  if (!/^[\x21-\x7e]+$/.test(value)) return "error.address.chars";
  if (!/^https:\/\//i.test(value)) return "error.address.scheme";
  const rest = value.slice(8);
  if (rest.includes("@")) return "error.address.user";
  const bare = rest.endsWith("/") ? rest.slice(0, -1) : rest;
  if (/[/?#\\%]/.test(bare)) return "error.address.path";
  const bracketed = bare.startsWith("[");
  const close = bare.indexOf("]");
  if (bracketed && close < 0) return "error.address.host";
  const host = bracketed ? bare.slice(0, close + 1) : bare.split(":")[0] ?? "";
  const after = bracketed ? bare.slice(close + 1) : bare.slice(host.length);
  if (!(bracketed ? IPV6.test(host) : HOST.test(host))) return "error.address.host";
  if (after === "") return null;
  const port = after.startsWith(":") ? after.slice(1) : "";
  if (!PORT.test(port) || Number(port) < 1 || Number(port) > 65535) return "error.address.port";
  return null;
}

/** The origin (scheme, host, port) `address` names, or null when it is not an address. */
function originOf(address: string): string | null {
  try {
    const origin = new URL(address.trim()).origin;
    return origin === "null" ? null : origin;
  } catch {
    return null;
  }
}

/**
 * Whether the saved access key still goes with `typed`: one is saved, and `typed` names the origin of
 * the saved address (case, a closing slash or the default port do not change it). The app never
 * sends a saved key to another origin, so the form asks for the key when this is false.
 */
export function savedKeyApplies(saved: Pick<RemoteStatus, "address" | "keySet">, typed: string): boolean {
  if (!saved.keySet || saved.address === null) return false;
  const was = originOf(saved.address);
  return was !== null && was === originOf(typed);
}

/** The words' key of what is wrong with `text` as an access key, or null. An empty key is fine only when one is saved (and goes to the same origin). */
export function keyProblem(text: string, keySet: boolean): RemoteBackendKey | null {
  if (text.trim() === "") return keySet ? null : "error.key.required";
  return KEY_SHAPE.test(text.trim()) ? null : "error.key.shape";
}

/** The sentence a thrown value carries: the command's plain-string error as is. */
function messageOf(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return rbt("error.unknown");
}

/** Where the commands go: the Tauri bridge, loaded on first use. */
export type RemoteBridge = () => Promise<Pick<TauriBridge, "invoke">>;

/** A command's outcome: the status, or the error text as the app wrote it. */
export type RemoteOutcome = { ok: true; status: RemoteStatus } | { ok: false; message: string };

async function call(bridge: RemoteBridge, command: string, args?: Record<string, unknown>): Promise<RemoteOutcome> {
  try {
    const status = await (await bridge()).invoke<RemoteStatus>(command, args);
    return { ok: true, status };
  } catch (err: unknown) {
    return { ok: false, message: messageOf(err) };
  }
}

/** The four commands over `bridge`. */
export function createRemoteBackend(bridge: RemoteBridge = tauriBridge) {
  return {
    get: () => call(bridge, "remote_backend_get"),
    /** Saves `address`; `key` is sent only when the person typed one (else the saved key stays). */
    save: (address: string, key: string) => {
      const typed = key.trim();
      return call(bridge, "remote_backend_set", typed === "" ? { address: address.trim() } : { address: address.trim(), key: typed });
    },
    clear: () => call(bridge, "remote_backend_clear"),
    /** Stops the sidecar and restarts the app; answers only when it could not. */
    async restart(): Promise<string> {
      try {
        await (await bridge()).invoke<null>("remote_backend_restart");
        return rbt("error.restart");
      } catch (err: unknown) {
        return messageOf(err);
      }
    },
  };
}
