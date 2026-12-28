// Investigate (on every error the interface shows): a new conversation in the current workspace,
// its first message sent at once, holding the error and what the surface knew of it, so the agent
// can look into it without asking. The context and the message builder are generic and pure, for
// any button that hands an error to an agent (an "Explain" on cards will reuse them).

import { knownConversation, startConversation } from "./client";
import type { ToolResult } from "./command";
import { ivs, type InvestigateKey } from "./investigateStrings";
import { conversationHref, framedWorkspace, navigate } from "./router";

/** Where an error showed. */
export type ErrorSurface =
  | "toast"
  | "bell"
  | "turn-failed"
  | "working-folder-failed"
  | "permission-refused"
  | "notification"
  | "tool-call"
  | "command"
  | "view-failed"
  | "cant-start"
  | "settings"
  | "install"
  | "workspace"
  | "conversation-panel"
  | "editor"
  | "terminal"
  | "card"
  | "explain";

/** The detail naming which page, section or dialog of a surface showed the error. */
export const AREA_DETAIL = "Page or section";

/**
 * The context of an error a page, section or dialog shows: where (`surface` and `area`, the
 * page or section name), its text, its plugin when the page is a plugin's, and any detail.
 */
export function areaContext(
  surface: ErrorSurface,
  area: string,
  message: string,
  more: { plugin?: string | undefined; details?: Readonly<Record<string, string>>; at?: Date } = {},
): ErrorContext {
  return {
    surface,
    message,
    ...(more.plugin === undefined || more.plugin === "" ? {} : { plugin: more.plugin }),
    details: { [AREA_DETAIL]: area, ...(more.details ?? {}) },
    at: more.at ?? new Date(),
  };
}

/** An error as a surface showed it, with whatever that surface knew around it. */
export interface ErrorContext {
  surface: ErrorSurface;
  /** The error's words, as shown. */
  message: string;
  /** The conversation it showed in or is about. */
  conversation?: { id: string; title?: string };
  /** The plugin it came from. */
  plugin?: string;
  /** The tool call that failed, with its arguments as the model sent them. */
  tool?: { name: string; args?: unknown };
  /** An error code or reason the surface has (a turn-failed reason, a card kind). */
  code?: string;
  /** Any other fact of the surface, one line each. */
  details?: Readonly<Record<string, string>>;
  /** When it showed: a `Date`, an ISO string, or milliseconds since the epoch. */
  at: Date | string | number;
}

/** The error's text is cut past this many characters. */
export const MESSAGE_MAX = 8000;
/** The arguments' text, whole, is cut past this many characters. */
export const ARGS_MAX = 4000;
/** One string inside the arguments (a file's content, a long prompt) is cut past this many. */
export const ARG_VALUE_MAX = 500;
/** A detail's value is cut past this many characters. */
const DETAIL_MAX = 500;

/** `text` cut to `max` characters, saying how many were cut. */
export function cut(text: string, max: number): string {
  return text.length <= max ? text : `${text.slice(0, max)}${ivs("msg.cut", { count: text.length - max })}`;
}

/** The text on one line: each line break, with the blanks around it, becomes one space. */
function oneLine(text: string): string {
  if (!text.includes("\n")) return text;
  return text
    .split("\n")
    .map((line, i, all) => (i === 0 ? line.trimEnd() : i === all.length - 1 ? line.trimStart() : line.trim()))
    .filter((line, i, all) => line !== "" || i === 0 || i === all.length - 1)
    .join(" ");
}

/** `text` in a fenced block that no backtick run inside it can close. */
export function fenced(text: string, lang: string): string {
  const longest = Math.max(0, ...Array.from(text.matchAll(/`+/g), (m) => m[0].length));
  const fence = "`".repeat(Math.max(3, longest + 1));
  return `${fence}${lang}\n${text}\n${fence}`;
}

/** `text` as inline code, safe whatever backticks it holds. */
export function code(text: string): string {
  const longest = Math.max(0, ...Array.from(text.matchAll(/`+/g), (m) => m[0].length));
  const ticks = "`".repeat(longest + 1);
  return longest > 0 ? `${ticks} ${text} ${ticks}` : `${ticks}${text}${ticks}`;
}

/** The time as ISO 8601, or as given when it does not read as one. */
export function isoOf(at: Date | string | number): string {
  const date = at instanceof Date ? at : new Date(at);
  return Number.isNaN(date.getTime()) ? String(at) : date.toISOString();
}

/**
 * The arguments as readable text, and whether it is JSON: a string as it is, anything else as
 * indented JSON with each long string inside cut, then the whole cut to `ARGS_MAX`.
 */
export function argsText(args: unknown): { text: string; json: boolean } {
  if (typeof args === "string") return { text: cut(args, ARGS_MAX), json: false };
  let text: string | undefined;
  try {
    text = JSON.stringify(args, (_key, value: unknown) => (typeof value === "string" ? cut(value, ARG_VALUE_MAX) : value), 2);
  } catch {
    text = undefined;
  }
  if (text === undefined) return { text: cut(String(args), ARGS_MAX), json: false };
  return { text: cut(text, ARGS_MAX), json: true };
}

/**
 * The first message of an investigation, in Markdown: what to do, the error in a block, the
 * context as a list (where it showed, conversation, plugin, tool, code, time, details), then the
 * tool's arguments in a block. Absent facts are left out; long text is cut, saying how much.
 */
export function buildInvestigateMessage(ctx: ErrorContext): string {
  const surfaceKey: InvestigateKey = `surface.${ctx.surface}`;
  const facts: string[] = [`- ${ivs("msg.surface")}: ${ivs(surfaceKey)}`];
  if (ctx.conversation !== undefined) {
    const { id, title } = ctx.conversation;
    const text = title === undefined || title.trim() === "" ? id : ivs("msg.conversationTitled", { id, title });
    facts.push(`- ${ivs("msg.conversation")}: ${text}`);
  }
  if (ctx.plugin !== undefined) facts.push(`- ${ivs("msg.plugin")}: ${code(ctx.plugin)}`);
  if (ctx.tool !== undefined) facts.push(`- ${ivs("msg.tool")}: ${code(ctx.tool.name)}`);
  if (ctx.code !== undefined && ctx.code !== "") facts.push(`- ${ivs("msg.code")}: ${code(ctx.code)}`);
  facts.push(`- ${ivs("msg.at")}: ${isoOf(ctx.at)}`);
  for (const [key, value] of Object.entries(ctx.details ?? {})) {
    if (value !== "") facts.push(`- ${key}: ${oneLine(cut(value, DETAIL_MAX))}`);
  }
  const sections = [
    ivs("msg.intro"),
    `## ${ivs("msg.error")}\n\n${fenced(cut(ctx.message, MESSAGE_MAX), "text")}`,
    `## ${ivs("msg.context")}\n\n${facts.join("\n")}`,
  ];
  if (ctx.tool !== undefined && ctx.tool.args !== undefined) {
    const args = argsText(ctx.tool.args);
    sections.push(`## ${ivs("msg.args", { tool: code(ctx.tool.name) })}\n\n${fenced(args.text, args.json ? "json" : "text")}`);
  }
  return `${sections.join("\n\n")}\n`;
}

/** A conversation as a context names it: its id, and its title when the shell knows it. */
export function conversationRef(id: string): { id: string; title?: string } {
  const title = knownConversation(id)?.title;
  return title === undefined || title === "" ? { id } : { id, title };
}

/** The plugin a dotted tool name belongs to (`git.status` → `git`); none for an undotted one. */
export function pluginOfTool(name: string): string | undefined {
  const dot = name.indexOf(".");
  return dot > 0 ? name.slice(0, dot) : undefined;
}

/**
 * What Investigate tells of a failed tool call: its result's text, the tool and its plugin, its
 * arguments as the model sent them, the conversation. `at` is now: a result keeps no time.
 */
export function toolCallContext(surface: "tool-call" | "command", conversation: string, tool: string, input: unknown, result: ToolResult): ErrorContext {
  const plugin = pluginOfTool(tool);
  return {
    surface,
    message: result.content,
    conversation: conversationRef(conversation),
    ...(plugin === undefined ? {} : { plugin }),
    tool: { name: tool, args: input },
    ...(result.failure === undefined ? {} : { code: result.failure }),
    details: { "Tool call id": result.toolCallId },
    at: new Date(),
  };
}

/**
 * The starts under way, by workspace and error (its message without the time it showed): a
 * button drawn anew while its first press is still starting (a popover closed and opened again,
 * a menu, the same failure drawn twice) has lost its own busy guard, so the guard is here.
 */
const starting = new Map<string, Promise<string>>();

/**
 * Starts a conversation in the current workspace (none outside any) whose first message,
 * sent at once, is `ctx`'s investigation, then opens it as the New conversation form does.
 * Rejects when the conversation could not be created (nothing exists then); a failed send
 * leaves the message unsent in its composer (`startConversation`). Answers its id. While one
 * start for the same error is under way, another answers that one's promise and starts nothing;
 * once it settles, a press starts again (a failure can be retried). Different errors are apart.
 */
export function investigate(ctx: ErrorContext): Promise<string> {
  const workspace = framedWorkspace();
  const key = `${workspace ?? ""}\n${buildInvestigateMessage({ ...ctx, at: 0 })}`;
  const pending = starting.get(key);
  if (pending) return pending;
  // Started a microtask later, so it is in the map before anything of it can settle.
  const start = Promise.resolve()
    .then(() => startConversation(workspace, buildInvestigateMessage(ctx)))
    .then((id) => {
      navigate(conversationHref(workspace, id, workspace));
      return id;
    })
    .finally(() => { starting.delete(key); });
  starting.set(key, start);
  return start;
}
