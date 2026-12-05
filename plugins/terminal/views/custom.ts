// The person's custom profiles as the editor handles them (wiki: Terminal plugin, Profiles; build
// step 19b): read from the backend's `custom_profiles`, turned into the editor's fields and back,
// and checked with the core's limits (`terminal.create`'s `custom`) so the person sees what is
// wrong before saving. Pure: no view, no calls. The backend checks them again, and the core too.

/** A custom profile, whole, as `custom_profiles` gives it. */
export interface CustomProfile {
  /** `custom:…`; empty for one not saved yet. */
  id: string;
  name: string;
  program: string;
  args: string[];
  /** The folder a session starts in; `null`: the workspace's. */
  cwd: string | null;
  env: Record<string, string>;
  /** A Lucide name. */
  icon: string;
}

/** The editor's fields, as typed. */
export interface Draft {
  name: string;
  program: string;
  /** The arguments on one line, split at spaces; a quoted part ("C:\My folder") is one. */
  args: string;
  cwd: string;
  /** One `NAME=value` a line. */
  env: string;
  icon: string;
}

/** A field the editor can name in its error line. */
export type Field = keyof Draft;

/** The core's limits (`papote-plugin-host`, `requests_terminal_custom.rs`). */
export const LIMITS = { name: 60, args: 64, argBytes: 4 * 1024, env: 64, valueBytes: 32 * 1024, icon: 40, path: 4096 } as const;

/** The icons offered, Lucide names: the core takes any, the editor offers these. */
export const ICONS = ["terminal", "square-terminal", "server", "cloud", "database", "container", "code", "git-branch", "monitor", "globe"] as const;

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const bytes = (s: string) => new TextEncoder().encode(s).length;

/** The profiles of a `custom_profiles`, `save_profile` or `remove_profile` answer; `null` when it is not one. */
export function customProfilesOf(answer: unknown): CustomProfile[] | null {
  if (!isObject(answer) || !Array.isArray(answer.profiles)) return null;
  const out: CustomProfile[] = [];
  for (const p of answer.profiles) {
    if (!isObject(p) || typeof p.id !== "string" || !p.id.startsWith("custom:") || typeof p.name !== "string" || typeof p.program !== "string") continue;
    const env: Record<string, string> = {};
    if (isObject(p.env)) for (const [k, v] of Object.entries(p.env)) if (typeof v === "string") env[k] = v;
    out.push({
      id: p.id,
      name: p.name,
      program: p.program,
      args: Array.isArray(p.args) ? p.args.filter((a): a is string => typeof a === "string") : [],
      cwd: typeof p.cwd === "string" && p.cwd !== "" ? p.cwd : null,
      env,
      icon: typeof p.icon === "string" && p.icon !== "" ? p.icon : "terminal",
    });
  }
  return out;
}

/** The arguments of one line: split at spaces and tabs; double quotes keep spaces in, and are dropped. */
export function splitArgs(line: string): string[] {
  const out: string[] = [];
  let current = "", quoted = false, started = false;
  for (const ch of line) {
    if (ch === "\"") {
      quoted = !quoted;
      started = true;
    } else if (!quoted && (ch === " " || ch === "\t")) {
      if (started) out.push(current);
      current = "";
      started = false;
    } else {
      current += ch;
      started = true;
    }
  }
  if (started) out.push(current);
  return out;
}

/** The line {@link splitArgs} reads back as `args`: an argument with a space, or empty, is quoted. */
export function joinArgs(args: readonly string[]): string {
  return args.map((a) => (a === "" || /[ \t]/.test(a) ? `"${a}"` : a)).join(" ");
}

/** The editor's fields for `profile`, or empty ones for a new profile. */
export function draftOf(profile: CustomProfile | null): Draft {
  if (!profile) return { name: "", program: "", args: "", cwd: "", env: "", icon: "terminal" };
  return {
    name: profile.name,
    program: profile.program,
    args: joinArgs(profile.args),
    cwd: profile.cwd ?? "",
    env: Object.entries(profile.env).map(([k, v]) => `${k}=${v}`).join("\n"),
    icon: profile.icon,
  };
}

/** What is wrong, as a key of the view's words and its values. */
export interface Problem {
  field: Field;
  key: "bad.name" | "bad.program" | "bad.args" | "bad.arg" | "bad.cwd" | "bad.envLine" | "bad.envName" | "bad.envPapote" | "bad.envTwice" | "bad.envCount" | "bad.envValue" | "bad.icon" | "bad.nul";
  vars?: Record<string, string | number>;
}

/** What `save_profile` takes from `draft`, or the first thing wrong, in the editor's order. */
export function profileOf(draft: Draft, id: string): { profile: Omit<CustomProfile, "id"> & { id?: string } } | { problem: Problem } {
  const fail = (field: Field, key: Problem["key"], vars?: Problem["vars"]) => ({ problem: vars ? { field, key, vars } : { field, key } });
  for (const field of ["name", "program", "args", "cwd", "env"] as const) if (draft[field].includes("\0")) return fail(field, "bad.nul");
  const name = draft.name.trim();
  if (name === "" || Array.from(name).length > LIMITS.name) return fail("name", "bad.name", { max: LIMITS.name });
  const program = draft.program.trim();
  if (program === "" || bytes(program) > LIMITS.path) return fail("program", "bad.program");
  const args = splitArgs(draft.args);
  if (args.length > LIMITS.args) return fail("args", "bad.args", { max: LIMITS.args });
  const long = args.findIndex((a) => bytes(a) > LIMITS.argBytes);
  if (long >= 0) return fail("args", "bad.arg", { n: long + 1, max: LIMITS.argBytes / 1024 });
  const cwd = draft.cwd.trim();
  if (bytes(cwd) > LIMITS.path) return fail("cwd", "bad.cwd");
  const env: Record<string, string> = {};
  const lines = draft.env.split(/\r?\n/);
  for (const [i, raw] of lines.entries()) {
    const line = raw.trim();
    if (line === "") continue;
    const at = line.indexOf("=");
    const n = i + 1;
    if (at <= 0) return fail("env", "bad.envLine", { n });
    const key = line.slice(0, at).trim();
    const value = line.slice(at + 1);
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) return fail("env", "bad.envName", { n, name: key });
    if (key.toUpperCase().startsWith("PAPOTE_")) return fail("env", "bad.envPapote", { n, name: key });
    if (Object.hasOwn(env, key)) return fail("env", "bad.envTwice", { n, name: key });
    if (bytes(value) > LIMITS.valueBytes) return fail("env", "bad.envValue", { n, max: LIMITS.valueBytes / 1024 });
    env[key] = value;
  }
  if (Object.keys(env).length > LIMITS.env) return fail("env", "bad.envCount", { max: LIMITS.env });
  if (draft.icon.length > LIMITS.icon || !/^[a-z0-9-]+$/.test(draft.icon)) return fail("icon", "bad.icon");
  const profile = { name, program, args, cwd: cwd === "" ? null : cwd, env, icon: draft.icon };
  return { profile: id === "" ? profile : { id, ...profile } };
}

/** A profile's line in the list: its program and arguments. */
export function commandLine(profile: CustomProfile): string {
  return [profile.program, joinArgs(profile.args)].filter((s) => s !== "").join(" ");
}
