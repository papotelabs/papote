// This window's own id for `pty.attach`: kept across a reload, so the server can tell the window's
// new connection from a second window and give the hold back at once. Not a secret and grants
// nothing: the server only lets it replace the hold of a stream of the same id that the same
// window already had.
//
// The id lives in memory. It is written to sessionStorage (per tab, kept by a reload) only as the
// page goes away, and the next page takes it out as it starts. So the storage holds no id while a
// page lives: a duplicated tab, or a window the page opens, starts with a copy of that storage,
// and must make its own id rather than take the hold from the live original.

const KEY = "papote.terminal.window";
const FORM = /^[A-Za-z0-9_-]{1,64}$/;

function fresh(): string {
  return `w${crypto.randomUUID()}`;
}

/** Does `act` on the storage; one that is unavailable or full is left alone. */
function quietly(act: () => void): void {
  try {
    act();
  } catch {
    // No storage: the id stays in memory, and the tab's next page makes its own.
  }
}

/** The id the tab's last page left, taken out of the storage; a new one when it left none the server would take. */
function take(): string {
  try {
    const left = sessionStorage.getItem(KEY);
    sessionStorage.removeItem(KEY);
    if (left !== null && FORM.test(left)) return left;
  } catch {
    // No storage: an id for this page's life.
  }
  return fresh();
}

// Taken as the shell starts, not on the first attach: a tab duplicated before then would copy it.
const id = take();

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", () => { quietly(() => { sessionStorage.setItem(KEY, id); }); });
  // Back from the page cache: this page lives again, its id in memory.
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) quietly(() => { sessionStorage.removeItem(KEY); });
  });
}

/** The window's id, the same for the page's life: the one its tab's last page had, else a new one. */
export function windowId(): string {
  return id;
}
