// The core's own grant in a workspace (wiki: Core tools and cards › Which programs: the grant):
// the programs the command tool `papote.run_trimmed` may run and the hosts its commands may reach.
// Read with `settings.coreGrant`, changed with `settings.changeCoreGrant`. Nothing publishes it
// (Always allow on a refusal card writes it silently), so the page reads it again when shown.
//
// The checks here only catch what is plainly not an entry before asking; the server is the judge
// (`-32602` with its words). The requests are in ui/settings/CoreGrant.tsx; this file is pure.

import type { CoreGrantChange } from "@bindings/CoreGrantChange";
import type { ItemsChange } from "@bindings/ItemsChange";
import { RpcFailure, codes } from "../api/rpc";

/** A change of the lists as `settings.changeCoreGrant` takes it: a program or a host by its name. */
export function coreChangeOf(change: ItemsChange): CoreGrantChange {
  const out: CoreGrantChange = {};
  const names = (items: readonly string[] | undefined, kind: string) =>
    (items ?? []).filter((i) => i.startsWith(`${kind}:`)).map((i) => i.slice(kind.length + 1));
  const removePrograms = names(change.remove, "program");
  const removeNetwork = names(change.remove, "network");
  if (removePrograms.length > 0) out.removePrograms = removePrograms;
  if (removeNetwork.length > 0) out.removeNetwork = removeNetwork;
  if ((change.block ?? []).length > 0) out.block = [...(change.block ?? [])];
  if ((change.unblock ?? []).length > 0) out.unblock = [...(change.unblock ?? [])];
  return out;
}

/** A field's text as an entry to add, or why it is not one. */
export type Entry = { ok: true; value: string } | { ok: false; error: string };

/** A program name: a bare name (`cargo`), never a path or a command line. */
export function programEntry(text: string, granted: readonly string[]): Entry {
  const name = text.trim();
  if (name === "") return { ok: false, error: "Type a program's name, such as cargo." };
  if (/[\\/]/.test(name)) return { ok: false, error: "A name, not a path: Papote finds it on PATH now and records where." };
  if (/\s/.test(name)) return { ok: false, error: "One program's name, without arguments." };
  if (granted.includes(name)) return { ok: false, error: `${name} is already granted.` };
  return { ok: true, value: name };
}

const NETWORK = /^(https?:\/\/[^\s/:]+(:\d{1,5})?|tcp:\/\/[^\s/:]+:\d{1,5})$/i;

/** A network entry: `https://host[:port]`, `http://host[:port]` or `tcp://host:port`. */
export function networkEntry(text: string, granted: readonly string[]): Entry {
  const entry = text.trim().replace(/\/$/, "");
  if (entry === "") return { ok: false, error: "Type a host, such as https://crates.io." };
  if (!NETWORK.test(entry)) {
    return { ok: false, error: "Write it as https://host, http://host or tcp://host:port (a port is optional for http and https)." };
  }
  if (granted.includes(entry)) return { ok: false, error: `${entry} is already allowed.` };
  return { ok: true, value: entry };
}

/** Whether a failure means the command tool is not available in this Papote (no sandbox). */
export function unavailable(err: unknown): boolean {
  return err instanceof RpcFailure && err.code === codes.conflict;
}

/** A failure in words: no commands here, a refused entry (the server's words), else the usual ones. */
export function grantErrorText(err: unknown, fallback: (err: unknown) => string): string {
  if (unavailable(err)) return COMMANDS_UNAVAILABLE;
  if (err instanceof RpcFailure && err.code === codes.invalidParams) return `Papote refused it: ${err.message}`;
  return fallback(err);
}

export const COMMANDS_UNAVAILABLE =
  "Commands are not available here: this Papote runs without its sandbox, so the Assistant cannot run programs.";
