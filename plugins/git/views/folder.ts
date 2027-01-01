// The folder a view looks at (wiki: Git plugin › Worktrees › The worktree selector): the main
// checkout, or a conversation's worktree the address names (`wt`), which the shell tells every
// view as its environment's `worktree`. Every call to the backend passes it as `folder`; a slug the
// backend no longer finds (`worktree-gone`) sends the address back to the main checkout once, and
// the view says so. The shell also drops `wt` by itself when the worktree's conversation ends:
// a view that was looking at it then asks whether it is gone (`checkLeft`), to say so too. Each
// view runs in its own worker, so each has its own copy of this state.

import { call, navigate } from "@papote/plugin/view";
import { asWorktrees } from "../shared/worktrees.ts";

let viewed: string | null = null;
/** The slug last found gone, said by the views until another folder is looked at. */
let gone: string | null = null;
/** The fall back is on its way: the change of folder it causes keeps `gone`; any other clears it. */
let falling = false;
/** The worktree looked at until the address went to the main checkout, not by a fall back: it may be gone. */
let left: string | null = null;

/** The worktree `init` or an environment change names; `null` for the main checkout. */
export function worktreeOf(init: { worktree?: unknown }): string | null {
  return typeof init.worktree === "string" && init.worktree !== "" ? init.worktree : null;
}

/** The slug of the worktree looked at, or null for the main checkout. */
export function viewedFolder(): string | null {
  return viewed;
}

/** Looks at `slug` (null: the main checkout); whether it is another folder than before. */
export function setViewedFolder(slug: string | null): boolean {
  if (slug === viewed) return false;
  left = slug === null && !falling ? viewed : null;
  viewed = slug;
  if (falling) falling = false;
  else gone = null;
  return true;
}

/**
 * After the address went from a worktree to the main checkout by another way than a fall back
 * (the person chose it, or the shell dropped it as its conversation ended), reads whether that
 * worktree is still listed; when it is not, or listed gone, it is said gone as a fall back would.
 * Whether it was found gone. A failed read says nothing.
 */
export async function checkLeft(): Promise<boolean> {
  const slug = left;
  left = null;
  if (slug === null) return false;
  const list = await call("worktrees", { only: slug }).then(asWorktrees, () => null);
  if (list?.state !== "ok") return false;
  const row = list.worktrees.find((r) => r.slug === slug);
  // Another folder looked at meanwhile, or a worktree still there: nothing to say.
  if (viewed !== null || gone !== null || (row !== undefined && !row.gone)) return false;
  gone = slug;
  return true;
}

/** `args` with `folder` when a worktree is looked at; as they are for the main checkout. */
export function withFolder<T extends Record<string, unknown>>(args: T): T & { folder?: string } {
  return viewed === null ? args : { ...args, folder: viewed };
}

/** Whether a notice's `folder` is the one looked at: one that names none (an older backend) is everyone's. */
export function sameFolder(data: unknown): boolean {
  if (typeof data !== "object" || data === null || !("folder" in data)) return true;
  const folder = (data as { folder: unknown }).folder;
  return (typeof folder === "string" ? folder : null) === viewed;
}

/** Looks at `slug` (null: the main checkout) everywhere: the shell changes `wt` and tells every view. */
export function lookAt(slug: string | null): void {
  navigate({ worktree: slug });
}

/**
 * The worktree looked at is gone: back to the main checkout, once for that slug, without a new
 * history entry (Back would only find it gone again).
 */
export function fallBack(): void {
  if (viewed === null || gone === viewed) return;
  gone = viewed;
  falling = true;
  navigate({ worktree: null, replace: true });
}

/** Stops saying a worktree was gone (the person went on: a refresh, another read). */
export function forgetGone(): void {
  gone = null;
}

/** The slug found gone, to say so, or null. */
export function goneFolder(): string | null {
  return gone;
}
