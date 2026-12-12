// Which plugin views are open, told to the backend so their plugin is not stopped idle (wiki:
// Plugin runtime › As built: the idle stop): `plugin.viewOpened` when a plugin's first view
// mounts in a workspace, `plugin.viewClosed` when its last one goes, counted here so many views
// of one plugin cost one pair. The server holds them per connection and closes them when the
// connection ends, so after a reconnect every plugin still showing a view is opened again.
// Tabs, panes and viewers count; a status item's view and a card do not (they are always there,
// and would keep every plugin up).

export interface ViewTellers {
  opened: (workspace: string, plugin: string) => Promise<unknown>;
  closed: (workspace: string, plugin: string) => Promise<unknown>;
  ready: () => boolean;
}

export interface OpenViews {
  /** A view mounted; call what it returns when it unmounts (once). */
  open: (workspace: string, plugin: string) => () => void;
  /** The connection said `hello` again: tell the server every plugin with a view open. */
  reconnected: () => void;
  /**
   * Settles once the server has answered the last `viewOpened` sent for the plugin (a first view,
   * or a reconnect's), whatever it answered: a request that needs an open view (`pty.attach`)
   * waits for it, since the server runs it in a task of its own and it could overtake the open.
   */
  told: (workspace: string, plugin: string) => Promise<void>;
  /** The plugins with a view open now, as `<workspace>\n<plugin>` (tests). */
  keys: () => string[];
}

const keyOf = (workspace: string, plugin: string) => `${workspace}\n${plugin}`;
const split = (key: string): [string, string] => {
  const at = key.indexOf("\n");
  return [key.slice(0, at), key.slice(at + 1)];
};

export function createOpenViews(tell: ViewTellers): OpenViews {
  const counts = new Map<string, number>();
  // A failure is not retried: the next reconnect tells again, and a view still open is told then.
  const quiet = (p: Promise<unknown>) => { p.catch(() => undefined); };
  const answered = new Map<string, Promise<void>>();
  const tellOpened = (workspace: string, plugin: string) => {
    const p = tell.opened(workspace, plugin);
    answered.set(keyOf(workspace, plugin), p.then(() => undefined, () => undefined));
  };

  const open = (workspace: string, plugin: string) => {
    const key = keyOf(workspace, plugin);
    const n = counts.get(key) ?? 0;
    counts.set(key, n + 1);
    if (n === 0 && tell.ready()) tellOpened(workspace, plugin);
    let done = false;
    return () => {
      if (done) return;
      done = true;
      const left = (counts.get(key) ?? 1) - 1;
      if (left > 0) {
        counts.set(key, left);
        return;
      }
      counts.delete(key);
      answered.delete(key);
      if (tell.ready()) quiet(tell.closed(workspace, plugin));
    };
  };

  const reconnected = () => {
    for (const key of counts.keys()) {
      const [workspace, plugin] = split(key);
      tellOpened(workspace, plugin);
    }
  };

  const told = (workspace: string, plugin: string) => answered.get(keyOf(workspace, plugin)) ?? Promise.resolve();

  return { open, reconnected, told, keys: () => [...counts.keys()] };
}
