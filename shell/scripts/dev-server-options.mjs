// What Vite's dev server watches, decided by who started it. Used by vite.config.ts.

/** The variable the desktop app's dev loop sets for its children (papote-app-dev.mjs). */
const DEV_LOOP_VAR = "PAPOTE_DEV_LOOP_REQUEST";

/**
 * Under the dev loop (`tauri dev --no-watch`, whose Vite is started by beforeDevCommand), the
 * person's window runs while agents edit shell/ files: a half-done edit must not reload it.
 * So Vite neither watches (`watch: null` creates no file watcher) nor pushes updates
 * (`hmr: false`), and serves every source from the copy it read at its start
 * (dev-source-snapshot.mjs, added when `inDevLoop`): a module first asked for late, such as a lazy
 * page, is never newer than those it imports. Shell changes arrive when the loop restarts, Vite
 * with it. Anywhere else (`pnpm dev`, an agent's own copy) Vite keeps its defaults, and this
 * returns nothing to override.
 * @param {Record<string, string | undefined>} env
 * @returns {{ hmr?: false, watch?: null }}
 */
export function devServerOptions(env) {
  return env[DEV_LOOP_VAR] ? { hmr: false, watch: null } : {};
}

/**
 * Whether this Vite serves the dev loop's window: the variable is set, and it is not Vitest (a
 * test run started by an agent inherits the app's environment, and reads its files as they are).
 * @param {Record<string, string | undefined>} env
 */
export function inDevLoop(env) {
  return Boolean(env[DEV_LOOP_VAR]) && !env.VITEST;
}
