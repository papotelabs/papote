// This window's own id for `pty.attach`: kept across a reload (sessionStorage is per tab and
// survives it), so the server can tell the window's new connection from a second window and give
// the hold back at once. Not a secret and grants nothing: the server only lets it replace the
// hold of a stream of the same id that the same window already had.

const KEY = "papote.terminal.window";
const FORM = /^[A-Za-z0-9_-]{1,64}$/;

let fallback: string | null = null;

function fresh(): string {
  return `w${crypto.randomUUID()}`;
}

/** The window's id: stored on first use; a new one for the page's life when storage is unavailable. */
export function windowId(): string {
  try {
    const kept = sessionStorage.getItem(KEY);
    if (kept !== null && FORM.test(kept)) return kept;
    const id = fresh();
    sessionStorage.setItem(KEY, id);
    return id;
  } catch {
    fallback ??= fresh();
    return fallback;
  }
}
