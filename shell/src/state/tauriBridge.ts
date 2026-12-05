// What the shell needs of the desktop app's Tauri API: `invoke` and `listen`, the payload left
// unchecked for the caller to read. Loaded on first use, and only inside the app, so a browser
// never loads the Tauri modules (as state/external.ts does with the opener).

export interface TauriBridge {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  listen(event: string, handler: (payload: unknown) => void): Promise<() => void>;
}

/** The real bridge, loaded on first use. */
export async function tauriBridge(): Promise<TauriBridge> {
  const [core, events] = await Promise.all([import("@tauri-apps/api/core"), import("@tauri-apps/api/event")]);
  return {
    invoke: <T,>(command: string, args?: Record<string, unknown>) => core.invoke<T>(command, args),
    listen: (event, handler) => events.listen<unknown>(event, (e) => { handler(e.payload); }),
  };
}
