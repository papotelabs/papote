// Small helpers of the Terminal tab that hold no view state: running a listing one at a time, and
// telling whether an address's `new=<token>` came from the command New terminal.

/**
 * `work` run one at a time: a call while it runs asks for one more run after it (the widget's
 * `exit` and `state: ended` and the core's push arrive together), and waits for it. `work` may
 * call `again()` to ask for another run itself, without waiting on its own run.
 */
export function oneAtATime(work: (again: () => void) => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let more = false;
  const again = () => { more = true; };
  return () => {
    if (running) {
      more = true;
      return running;
    }
    running = (async () => {
      try {
        do {
          more = false;
          await work(again);
        } while (more);
      } finally {
        running = null;
      }
    })();
    return running;
  };
}

/**
 * Whether `token` (the address's `new=`) is one the command New terminal gave and not used yet
 * (`take_new`): a link that only says `new=1` (an agent's reply, a Markdown file) must not start a
 * shell as the person. A failure says no.
 */
export async function newAsked(token: string, call: (handler: string, args: Record<string, unknown>) => Promise<unknown>): Promise<boolean> {
  try {
    const answer = await call("take_new", { token });
    return typeof answer === "object" && answer !== null && (answer as { start?: unknown }).start === true;
  } catch (e) {
    console.warn(`terminal: the new terminal's token could not be checked: ${e instanceof Error ? e.message : String(e)}`);
    return false;
  }
}
