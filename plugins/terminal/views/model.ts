// What the Terminal tab knows, read from the backend's answers with care, and the choices it
// makes from them (wiki: Terminal plugin, The Terminal tab): which session is shown, what a tab
// is called, which profiles the + menu lists, whether closing must ask. Pure: no view, no calls.

import type { Strings } from "./strings.ts";

/**
 * A profile of the + menu (`list_profiles`): a shell the core detected, or one of the person's
 * custom profiles (`source: "custom"`, kept by the backend). argv and environment never come here.
 */
export interface Profile {
  id: string;
  name: string;
  /** A Lucide name. */
  icon: string;
  default: boolean;
  /** The person's own (`custom:…`), never the default. */
  custom: boolean;
}

/** A session as `list_sessions` gives it, the fields the tab uses. */
export interface Session {
  id: string;
  /** The session's own name; `null` for the automatic one. */
  name: string | null;
  profile: string;
  /** The folder it started in, as the core gives it; `null` when not given (Duplicate then starts in the workspace's). */
  cwd: string | null;
  state: "running" | "ended";
  exitCode: number | null;
  /**
   * As last listed: `true` while a program runs in front of the shell, `false` at its prompt (or
   * ended), `null` when the core cannot tell (its check failed, or the shell does not show its
   * prompt again, as PowerShell's `Start-Sleep` or a program inside WSL). A running session the
   * core says nothing readable of is `null` too.
   */
  busy: boolean | null;
  /** The foreground programs' names, when the core gives them (it gives only `busy`, true, false or null, today). */
  programs: string[];
  /** Opened by an agent, not by the person. */
  agent: boolean;
  /**
   * The id of the conversation whose agent opened it (`owner.conversation`), when the core gives
   * it; `null` for the person's.
   */
  conversation: string | null;
  /** The conversation's current title (`owner.title`, read at each listing); `null` when it has none or the session is not an agent's. */
  title: string | null;
  /** Not the core's: a tab of the layout whose session ended with a server restart (`restore.ts`). */
  restored: boolean;
  /** Seconds since it last printed, as the core counted them when listing; absent when it never printed. */
  lastOutputAgoS?: number;
}

import { isObject } from "@papote/plugin/view";
const nonEmpty = (v: unknown): v is string => typeof v === "string" && v.trim() !== "";

/** The profiles of a `list_profiles` answer; `null` when it is not one. A malformed row is skipped. */
export function profilesOf(answer: unknown): Profile[] | null {
  if (!isObject(answer) || !Array.isArray(answer.profiles)) return null;
  const out: Profile[] = [];
  for (const p of answer.profiles) {
    if (!isObject(p) || !nonEmpty(p.id) || out.some((o) => o.id === p.id)) continue;
    const custom = p.source === "custom";
    out.push({ id: p.id, name: nonEmpty(p.name) ? p.name : p.id, icon: nonEmpty(p.icon) ? p.icon : "terminal", default: p.default === true && !custom, custom });
  }
  return out;
}

/** The sessions of a `list_sessions` answer, oldest first; `null` when it is not one. */
export function sessionsOf(answer: unknown): Session[] | null {
  if (!isObject(answer) || !Array.isArray(answer.sessions)) return null;
  const out: Session[] = [];
  for (const s of answer.sessions) {
    if (!isObject(s) || !nonEmpty(s.session) || out.some((o) => o.id === s.session)) continue;
    out.push(sessionOf(s, s.session));
  }
  return out;
}

/** One session of a `list_sessions` answer, `id` being its checked id. */
function sessionOf(s: Record<string, unknown>, id: string): Session {
  const owner = isObject(s.owner) && s.owner.kind === "agent" ? s.owner : null;
  const state = s.state === "ended" ? "ended" : "running";
  return {
    id,
    name: nonEmpty(s.name) ? s.name : null,
    profile: typeof s.profile === "string" ? s.profile : "",
    cwd: nonEmpty(s.cwd) ? s.cwd : null,
    state,
    exitCode: typeof s.exitCode === "number" && Number.isFinite(s.exitCode) ? s.exitCode : null,
    busy: busyOf(state, s.busy),
    programs: Array.isArray(s.programs) ? s.programs.filter(nonEmpty) : [],
    agent: owner !== null,
    conversation: owner && nonEmpty(owner.conversation) ? owner.conversation : null,
    title: owner && nonEmpty(owner.title) ? owner.title.trim() : null,
    restored: false,
    ...(typeof s.lastOutputAgoS === "number" && Number.isFinite(s.lastOutputAgoS) && s.lastOutputAgoS >= 0 ? { lastOutputAgoS: s.lastOutputAgoS } : {}),
  };
}

/** A session's `busy`: nothing runs in an ended one; a running one's missing or malformed value is "cannot tell". */
function busyOf(state: Session["state"], busy: unknown): boolean | null {
  if (state === "ended") return false;
  return typeof busy === "boolean" ? busy : null;
}

/** The session id of a `create` answer; `null` when there is none. */
export function createdOf(answer: unknown): string | null {
  return isObject(answer) && nonEmpty(answer.session) ? answer.session : null;
}

/** The + menu's profiles: the default first, then every other detected one in the core's order, then the custom ones. */
export function menuProfiles(profiles: readonly Profile[]): Profile[] {
  const first = profiles.find((p) => p.default);
  const rest = profiles.filter((p) => p !== first);
  return [...(first ? [first] : []), ...rest.filter((p) => !p.custom), ...rest.filter((p) => p.custom)];
}

/**
 * The profile a New button and `?new=1` start: the default, else the first detected; `null` when
 * none. Never a custom one: `defaultProfile` names a detected profile for now (step 19b).
 */
export function defaultProfile(profiles: readonly Profile[]): Profile | null {
  return profiles.find((p) => p.default) ?? profiles.find((p) => !p.custom) ?? null;
}

/** A session's name: its own, else its profile's, else the profile id. */
export function nameOf(session: Session, profiles: readonly Profile[]): string {
  return session.name ?? profiles.find((p) => p.id === session.profile)?.name ?? (session.profile || session.id);
}

/** The longest name the core takes, counted in characters (code points), as the core counts them. */
export const NAME_MAX = 60;

/** `typed`, cut at {@link NAME_MAX} characters: typing stops there. */
export function capName(typed: string): string {
  const chars = Array.from(typed);
  return chars.length > NAME_MAX ? chars.slice(0, NAME_MAX).join("") : typed;
}

/**
 * The name to send for `typed` in the rename field of `session`: the trimmed text, `null` for the
 * automatic name (an empty field), or `undefined` when nothing changes (the name it has, or the
 * automatic name typed back while it has no name of its own).
 */
export function renameTo(session: Session, typed: string, profiles: readonly Profile[]): string | null | undefined {
  const name = capName(typed).trim();
  if (name === "") return session.name === null ? undefined : null;
  if (name === session.name) return undefined;
  if (session.name === null && name === nameOf(session, profiles)) return undefined;
  return name;
}

/**
 * The icon of a session's tab: its profile's, an agent's too (its mark is the tab's pill, `agentbar.ts`);
 * a restored agent tab, which has no live owner and no pill, keeps `bot`.
 */
export function iconOf(session: Session, profiles: readonly Profile[]): string {
  if (session.agent && session.restored) return "bot";
  return profiles.find((p) => p.id === session.profile)?.icon ?? "terminal";
}

/** A tab's label: the name, and for an ended session its exit code (the strip's state mark). */
export function tabLabel(session: Session, profiles: readonly Profile[], words: Strings): string {
  const name = nameOf(session, profiles);
  if (session.state === "running") return name;
  // The code as written: an exit code is an identifier, not a quantity to group by thousands.
  return session.exitCode === null ? words.t("tab.endedNoCode", { name }) : words.t("tab.ended", { name, code: String(session.exitCode) });
}

/**
 * The session to show: the one the address asks for when it exists, else the one shown when it
 * still exists, else the first; `null` with none.
 */
export function pick(sessions: readonly Session[], asked: string | null, shown: string | null): string | null {
  const has = (id: string | null): id is string => id !== null && sessions.some((s) => s.id === id);
  if (has(asked)) return asked;
  if (has(shown)) return shown;
  return sessions[0]?.id ?? null;
}

/** The session to show once `closed` is gone from `before`: the next one, else the one before. */
export function afterClose(before: readonly Session[], closed: string): string | null {
  const at = before.findIndex((s) => s.id === closed);
  const rest = before.filter((s) => s.id !== closed);
  if (rest.length === 0) return null;
  return (rest[Math.min(Math.max(at, 0), rest.length - 1)] as Session).id;
}

/**
 * What closing `session` must ask first: `null` when it closes at once (an idle prompt, an ended
 * session). A running session the core cannot tell about (`busy: null`) is asked about too.
 */
export function closeQuestion(session: Session, profiles: readonly Profile[], words: Strings): { title: string; text: string; agent: boolean } | null {
  if (session.state !== "running" || session.busy === false) return null;
  const name = nameOf(session, profiles);
  let text: string;
  if (session.busy === null) text = words.t("close.unsure", { name });
  else if (session.programs.length > 0) text = words.t("close.busy", { name, program: session.programs.join(", ") });
  else text = words.t("close.busyUnnamed", { name });
  return { title: words.t("close.title", { name }), text, agent: session.agent };
}

/** The keys of `ui-terminal` the plugin's settings give, with their JSON types. */
const LOOK: Record<string, "number" | "string" | "boolean"> = {
  fontSize: "number",
  fontFamily: "string",
  cursorStyle: "string",
  cursorBlink: "boolean",
  scrollback: "number",
  bell: "string",
  copyOnSelect: "boolean",
  warnMultilinePaste: "boolean",
};

type LookValue = number | string | boolean;

/** The widget props of a `look` answer or event: only known keys of the right type. */
export function lookOf(value: unknown): Record<string, LookValue> {
  const out: Record<string, LookValue> = {};
  if (!isObject(value)) return out;
  for (const [key, type] of Object.entries(LOOK)) {
    const v = value[key];
    if (typeof v === type && (type !== "number" || Number.isFinite(v)) && (type !== "string" || nonEmpty(v))) out[key] = v as number | string | boolean;
  }
  if (out.cursorStyle !== undefined && !["block", "bar", "underline"].includes(out.cursorStyle as string)) delete out.cursorStyle;
  if (out.bell !== undefined && !["off", "visual", "sound"].includes(out.bell as string)) delete out.bell;
  return out;
}

/** The session an address's context names (`?session=<id>`), if any. */
export function sessionAsked(context: Record<string, unknown>): string | null {
  const query = context.query;
  if (!isObject(query)) return null;
  return nonEmpty(query.session) ? query.session : null;
}

/** Why a call failed, in words. */
export function reasonOf(e: unknown): string {
  if (isObject(e) && typeof e.message === "string") return e.message;
  return String(e);
}
