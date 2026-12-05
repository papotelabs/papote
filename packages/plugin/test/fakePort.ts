// A fake worker scope for the view's tests.

import type { ShellMessage, WorkerMessage } from "../src/protocol";
import type { Port } from "../src/view/view";

/** What the view posts, and a way to post it shell messages. */
export function fakePort() {
  const posted: WorkerMessage[] = [];
  let listener: ((event: { data: unknown }) => void) | null = null;
  const port: Port = {
    postMessage: (message) => { posted.push(message); },
    addEventListener: (_type, fn) => { listener = fn; },
  };
  const shell = (message: ShellMessage) => { listener?.({ data: message }); };
  return { port, posted, shell };
}
