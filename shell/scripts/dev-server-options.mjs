// What Vite's dev server watches, decided by who started it. Used by vite.config.ts.

/** The variable the desktop app's dev loop sets for its children (papote-app-dev.mjs). */
const DEV_LOOP_VAR = "PAPOTE_DEV_LOOP_REQUEST";

/**
 * Under the dev loop (`tauri dev --no-watch`, whose Vite is started by beforeDevCommand), the
 * person's window runs while agents edit shell/ files: a half-done edit must not reload it.
 * So Vite neither watches (`watch: null` creates no file watcher) nor pushes updates
 * (`hmr: false`): shell changes arrive when the loop restarts. Anywhere else (`pnpm dev`, an
 * agent's own copy) Vite keeps its defaults, and this returns nothing to override.
 * @param {Record<string, string | undefined>} env
 * @returns {{ hmr?: false, watch?: null }}
 */
export function devServerOptions(env) {
  return env[DEV_LOOP_VAR] ? { hmr: false, watch: null } : {};
}
