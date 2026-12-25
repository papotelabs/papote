// Settings › General › Remote backend (desktop app only): the client side of the app's
// `remote_backend_*` commands (crates/papote-app/src/remote_commands.rs, main window only) and the
// checks the form runs before calling them. The app checks again; these only give the answer
// early. `remote_backend_get` is a plain invoke; set, clear and restart need the launch key that only
// the app's launch seam holds, so they go through it (api/launch.ts). The access key lives in the
// caller's hands for one `save` call and is never kept here.

import { seamRemoteClear, seamRemoteRestart, seamRemoteSet } from "../api/launch";
import { isHexToken, trimmedText } from "../api/hexText";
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
const PORT = /^[0-9]{1,5}$/;
const HOST = /^(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*$/i;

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
  // The app refuses an IPv6 literal (its certificate would name an address): a host name is the way.
  if (bare.startsWith("[")) return "error.address.ipv6";
  const host = bare.split(":")[0] ?? "";
  const after = bare.slice(host.length);
  if (!HOST.test(host)) return "error.address.host";
  if (after === "") return null;
  const port = after.startsWith(":") ? after.slice(1) : "";
  if (!PORT.test(port) || Number(port) < 1 || Number(port) > 65535) return "error.address.port";
  return null;
}

/** Whether `value` has the shape of the app's status answer; its fields are read once, so a getter cannot answer twice. */
export function isRemoteStatus(value: unknown): value is RemoteStatus {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  const text = (x: unknown): boolean => x === null || typeof x === "string";
  const { address, keySet, active, activeAddress, problem, restartRequired, enabled } = v;
  return (
    text(address) && text(activeAddress) && text(problem) &&
    typeof keySet === "boolean" && typeof restartRequired === "boolean" && typeof enabled === "boolean" &&
    (active === "local" || active === "saved" || active === "env" || active === "broken")
  );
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
  const typed = trimmedText(text);
  if (typed === "") return keySet ? null : "error.key.required";
  return isHexToken(typed) ? null : "error.key.shape";
}

/** The sentence a thrown value carries: the command's plain-string error as is. */
function messageOf(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return rbt("error.unknown");
}

/** Where `remote_backend_get` goes: the Tauri bridge, loaded on first use. */
export type RemoteBridge = () => Promise<Pick<TauriBridge, "invoke">>;

/**
 * Where the commands that change the setting go: the app's launch seam (api/launch.ts), the only
 * holder of the launch key they need. A direct `invoke` of them is refused by the app.
 */
export interface RemoteSeam {
  set: (address: string, accessKey?: string | null) => Promise<unknown>;
  clear: () => Promise<unknown>;
  restart: () => Promise<unknown>;
}

const launchSeam: RemoteSeam = { set: seamRemoteSet, clear: seamRemoteClear, restart: seamRemoteRestart };

/** A command's outcome: the status, or the error text as the app wrote it. */
export type RemoteOutcome = { ok: true; status: RemoteStatus } | { ok: false; message: string };

/** The outcome of a command that answers the status: checked, never cast. */
async function outcome(run: () => Promise<unknown>): Promise<RemoteOutcome> {
  try {
    const status = await run();
    return isRemoteStatus(status) ? { ok: true, status } : { ok: false, message: rbt("error.unknown") };
  } catch (err: unknown) {
    return { ok: false, message: messageOf(err) };
  }
}

/** The four commands: `get` over `bridge`, the others over `seam`. */
export function createRemoteBackend(bridge: RemoteBridge = tauriBridge, seam: RemoteSeam = launchSeam) {
  return {
    get: () => outcome(async () => (await bridge()).invoke<unknown>("remote_backend_get")),
    /** Saves `address`; `key` is sent only when the person typed one (else the saved key stays). */
    save: (address: string, key: string) => {
      const typed = trimmedText(key);
      return outcome(() => (typed === "" ? seam.set(trimmedText(address)) : seam.set(trimmedText(address), typed)));
    },
    clear: () => outcome(() => seam.clear()),
    /** Stops the sidecar and restarts the app; answers only when it could not. */
    async restart(): Promise<string> {
      try {
        await seam.restart();
        return rbt("error.restart");
      } catch (err: unknown) {
        return messageOf(err);
      }
    },
  };
}
