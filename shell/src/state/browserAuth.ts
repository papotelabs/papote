// What the shell does around the browser sign-in (api/session.ts, ui/SignIn.tsx): the session
// lost (the server refused it, or it expired), Sign out and Sign out everywhere. All end in a reload of the page: it
// drops every store the previous session filled (nothing of it survives for the next sign-in) and
// boots into the sign-in screen, which main.tsx shows while no session is live.
//
// Nothing here does anything in the desktop app or `pnpm dev`: `signedInBrowser()` is false there.

import { isBrowserMode } from "../api/launch";
import { clearSession, loadSession, signOut, signOutEverywhere, type SignOutResult } from "../api/session";

/** The tab's note, in `sessionStorage`, that the page reloaded because the session ended. */
export const ENDED_NOTE_KEY = "papote.session-ended";

/** What the functions below need of the page; tests pass fakes. */
export interface AuthPage {
  reload: () => void;
  /** Where the "your session ended" note is kept for the next page load. */
  note: Pick<Storage, "getItem" | "setItem" | "removeItem"> | null;
}

function sessionStore(): AuthPage["note"] {
  try {
    return typeof sessionStorage === "undefined" ? null : sessionStorage;
  } catch {
    return null; // access denied by the browser's settings
  }
}

function page(): AuthPage {
  return { reload: () => { location.reload(); }, note: sessionStore() };
}

/** Whether this page is a browser tab holding a live session: the one case where Sign out means something. */
export function signedInBrowser(): boolean {
  return isBrowserMode() && loadSession() !== null;
}

/** What stops the shell's connection: set by state/client.ts, which makes it (this file cannot import it back). */
let stopConnection: () => void = () => undefined;

/** Tells this module how to stop the connection; called once by state/client.ts. */
export function setConnectionStop(stop: () => void): void {
  stopConnection = stop;
}

/** What drops this browser's push subscription and its kept id: set by state/pushLive.ts in a browser tab. */
let forgetPush: () => Promise<void> = () => Promise.resolve();

/** Tells this module how to forget push on this device at a sign-out; called once by state/pushLive.ts. */
export function setPushForget(forget: () => Promise<void>): void {
  forgetPush = forget;
}

/** The longest a sign-out waits for push to be forgotten: a hang never holds it up. */
export const PUSH_FORGET_MS = 1_500;

/** Runs `forget`, waiting `ms` at most; a failure or a hang is let go. */
async function forgetBounded(forget: () => Promise<void>, ms: number): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      Promise.resolve().then(forget).catch(() => undefined),
      new Promise<void>((resolve) => { timer = setTimeout(resolve, ms); }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

/** True from the moment the person presses Sign out: a deliberate sign-out is never "session expired". */
let signingOut = false;

/** The server no longer accepts the session: forget it, leave a note for the sign-in screen, load the page again. Nothing while a sign-out is under way. */
export function sessionLost(p: AuthPage = page()): void {
  if (signingOut) return;
  clearSession();
  try {
    p.note?.setItem(ENDED_NOTE_KEY, "1");
  } catch {
    // The sign-in screen then shows no note.
  }
  p.reload();
}

/** Reads and clears the "session ended" note: true when the page reloaded because the session ended. */
export function takeEndedNote(p: Pick<AuthPage, "note"> = page()): boolean {
  try {
    const had = p.note?.getItem(ENDED_NOTE_KEY) === "1";
    p.note?.removeItem(ENDED_NOTE_KEY);
    return had;
  } catch {
    return false;
  }
}

/** What a sign-out that did not reach the server left to end there by itself: this tab's session, or every session. */
export type NotReached = "session" | "everywhere";

/**
 * Sign out: stops the connection first (so the socket the server closes after the DELETE is no
 * "session lost", and nothing reconnects), drops this browser's push subscription and its kept id
 * (best effort, `PUSH_FORGET_MS` at most; the server removes the session's subscriptions with the
 * DELETE), ends the session on the server (best effort), forgets it here, and loads the page again
 * (the sign-in screen, with no "session ended" note). A server that could not be reached leaves
 * the session to expire by itself: this tab is signed out all the same, and the sign-in screen says
 * so (the note), as for {@link signOutEverywhereAndReload}. A session that expires
 * ({@link sessionLost}) keeps push: the person did not sign out.
 */
export async function signOutAndReload(
  p: AuthPage = page(),
  end: () => Promise<SignOutResult> = () => signOut(),
  stop: () => void = () => { stopConnection(); },
  forget: () => Promise<void> = () => forgetPush(),
): Promise<void> {
  await leave(p, stop, forget, async () => ((await end()) === "unreachable" ? "session" : null));
}

/** The tab's note, in `sessionStorage`, that a sign-out could not reach the server: which one ({@link NotReached}). */
export const NOT_REACHED_NOTE_KEY = "papote.signout-not-reached";

/**
 * Sign out everywhere: the same as {@link signOutAndReload}, but the server ends every session
 * (`DELETE /papote/sessions`). A server that could not be reached leaves the others to expire by
 * themselves: this tab is signed out all the same, and the sign-in screen says so (the note).
 */
export async function signOutEverywhereAndReload(
  p: AuthPage = page(),
  end: () => Promise<SignOutResult> = () => signOutEverywhere(),
  stop: () => void = () => { stopConnection(); },
  forget: () => Promise<void> = () => forgetPush(),
): Promise<void> {
  await leave(p, stop, forget, async () => ((await end()) === "unreachable" ? "everywhere" : null));
}

/** Reads and clears the note that a sign-out could not reach the server: which one, or null when there is none. */
export function takeNotReachedNote(p: Pick<AuthPage, "note"> = page()): NotReached | null {
  try {
    const had = p.note?.getItem(NOT_REACHED_NOTE_KEY) ?? null;
    p.note?.removeItem(NOT_REACHED_NOTE_KEY);
    return had === "session" || had === "everywhere" ? had : null;
  } catch {
    return null;
  }
}

/** Stops the connection, forgets push here, runs `end` (what the server was not reached for, or null), forgets the session and loads the page again. */
async function leave(p: AuthPage, stop: () => void, forget: () => Promise<void>, end: () => Promise<NotReached | null>): Promise<void> {
  signingOut = true;
  let notReached: NotReached | null = null;
  try {
    stop();
    await forgetBounded(forget, PUSH_FORGET_MS);
    notReached = await end();
  } finally {
    clearSession();
    try {
      p.note?.removeItem(ENDED_NOTE_KEY);
      if (notReached === null) p.note?.removeItem(NOT_REACHED_NOTE_KEY);
      else p.note?.setItem(NOT_REACHED_NOTE_KEY, notReached);
    } catch {
      // The storage refuses: the sign-in screen then shows no note.
    }
    p.reload();
    // The connection is stopped, so nothing reports a lost session while the page unloads.
    signingOut = false;
  }
}
