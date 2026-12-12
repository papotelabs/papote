// What other plugins say about the Explorer's rows (the `files.tree.decorations` slot, answered by
// the backend's `tree.decorations`): a letter and a tone per path (git: M, A, U, D…), and for a
// folder the most severe tone among what is inside it. Pure, apart from `DecorationPoller`'s timer.

import { call, createPoller, onVisibilityChange, type Poller } from "@papote/plugin/view";
import type { Tone } from "@papote/plugin";
import { ancestors } from "./tree.ts";

/**
 * How often the decorations are asked again while the Explorer is shown, in milliseconds: a safety
 * net. A save, a rename and a change on disk ask at once (`refresh`); each ask holds Files' serial
 * backend for as long as the slowest contributor (up to 10 s), so it is not asked every few seconds.
 */
export const DECORATIONS_MS = 30_000;

/** At most this many items are kept (the backend's own limit). */
const MAX_ITEMS = 20000;
/** The longest title, in characters, and path, in bytes (the backend's `TITLE_MAX`, `PATH_MAX`). */
const TITLE_MAX = 200;
const PATH_MAX = 4096;

/** The tones, most severe first. */
const SEVERITY: readonly Tone[] = ["danger", "warning", "success", "primary", "neutral"];

/** What a row draws of its decoration. */
export interface Decoration {
  letter: string;
  tone: Tone;
  title: string;
}

/** The decorations by path. */
export type DecorationMap = ReadonlyMap<string, Decoration>;

const isTone = (v: unknown): v is Tone => typeof v === "string" && (SEVERITY as readonly string[]).includes(v);

/**
 * A path as the backend lets it through (decorations.rs, `validate`): relative to the workspace,
 * `/`-separated, no `.`, `..` or empty segment, no `\`, NUL or drive letter.
 */
function isRelPath(path: string): boolean {
  return (
    path !== "" &&
    new TextEncoder().encode(path).length <= PATH_MAX &&
    !path.includes("\\") &&
    !path.includes("\0") &&
    path[1] !== ":" &&
    path.split("/").every((s) => s !== "" && s !== "." && s !== "..")
  );
}

/**
 * The decorations an answer `{ items }` holds, by path. The same rule as the backend's: an item
 * that is not a relative path, a 1–2 character letter, a known tone and a title of at most 200
 * characters (or none) is left out; anything else than an answer gives none.
 */
export function decorationsOf(answer: unknown): Map<string, Decoration> {
  const out = new Map<string, Decoration>();
  const items = typeof answer === "object" && answer !== null ? (answer as { items?: unknown }).items : undefined;
  if (!Array.isArray(items)) return out;
  for (const item of items.slice(0, MAX_ITEMS)) {
    if (typeof item !== "object" || item === null) continue;
    const { path, letter, tone, title = "" } = item as Record<string, unknown>;
    if (typeof path !== "string" || !isRelPath(path) || typeof letter !== "string" || !isTone(tone)) continue;
    const chars = [...letter];
    if (chars.length < 1 || chars.length > 2 || letter.trim() === "") continue;
    const text = title === null ? "" : title;
    if (typeof text !== "string" || [...text].length > TITLE_MAX) continue;
    out.set(path, { letter, tone, title: text });
  }
  return out;
}

/** The most severe of two tones. */
function worse(a: Tone, b: Tone): Tone {
  return SEVERITY.indexOf(a) <= SEVERITY.indexOf(b) ? a : b;
}

/**
 * Each folder holding a decorated path, with the most severe tone among them (danger, warning,
 * success, primary, neutral). A folder's own decoration counts for the folders above it.
 */
export function rollUp(map: DecorationMap): Map<string, Tone> {
  const out = new Map<string, Tone>();
  for (const [path, d] of map) {
    for (const dir of ancestors(path)) {
      const known = out.get(dir);
      out.set(dir, known === undefined ? d.tone : worse(known, d.tone));
    }
  }
  return out;
}

/** Whether two maps hold the same decorations. */
export function sameDecorations(a: DecorationMap, b: DecorationMap): boolean {
  if (a.size !== b.size) return false;
  for (const [path, d] of a) {
    const o = b.get(path);
    if (o?.letter !== d.letter || o.tone !== d.tone || o.title !== d.title) return false;
  }
  return true;
}

/** The row props a path's decoration gives: its own, else a folder's roll-up, else none. */
export function rowLook(
  map: DecorationMap,
  rolled: ReadonlyMap<string, Tone>,
  path: string,
  dir: boolean,
  containsChanges: string,
): { tone?: Tone; decoration?: { letter: string; tone: Tone; title: string } } {
  const own = map.get(path);
  if (own) return { tone: own.tone, decoration: { letter: own.letter, tone: own.tone, title: own.title } };
  const tone = dir ? rolled.get(path) : undefined;
  if (tone === undefined) return {};
  return { tone, decoration: { letter: "•", tone, title: containsChanges } };
}

/** What the poller does with the decorations it reads. */
export interface DecorationHooks {
  /** The decorations changed: redraw. */
  changed(): void;
}

/**
 * Keeps the decorations: asks `tree.decorations` when started, every DECORATIONS_MS, and when
 * told (`refresh`), but not while the tab is hidden. An error (or Files without contributors)
 * leaves no decorations, silently.
 */
export class Decorations {
  map: DecorationMap = new Map();
  rolled: ReadonlyMap<string, Tone> = new Map();
  private readonly poller: Poller;
  private readonly hooks: DecorationHooks;

  constructor(hooks: DecorationHooks) {
    this.hooks = hooks;
    this.poller = createPoller<unknown>({
      read: () => call<unknown>("tree.decorations", {}),
      onAnswer: (answer) => { this.set(decorationsOf(answer)); },
      onError: () => { this.set(new Map()); },
      everyMs: DECORATIONS_MS,
      // The first look comes with `refresh`, once the view is initialised (a call before is refused).
      readOnStart: false,
    });
    onVisibilityChange((shown) => { this.poller.setVisible(shown); });
  }

  private set(next: Map<string, Decoration>): void {
    if (sameDecorations(this.map, next)) return;
    this.map = next;
    this.rolled = rollUp(next);
    this.hooks.changed();
  }

  /** Starts asking (the Explorer is shown). */
  start(): void {
    this.poller.start();
  }

  /** Stops asking (the Explorer is not shown). */
  stop(): void {
    this.poller.stop();
  }

  /** Asks now (something was saved, made, renamed or deleted). */
  refresh(): void {
    this.poller.refresh();
  }
}
