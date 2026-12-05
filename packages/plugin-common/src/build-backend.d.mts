export interface BuildBackendOptions {
  /** The plugin's folder (a `file:` URL, or a path). */
  root: URL | string;
  /** The plugin's name, as the messages say it (`wiki`). */
  name: string;
  /** The file cargo builds (`papote_plugin_wiki.wasm`): the artifact is found by this name. */
  wasm: string;
  /** Where the component goes, relative to `root` and `/`-separated (`dist/backend/wiki.wasm`). */
  out: string;
  /** The crate's folder, relative to `root`; `backend` by default. */
  crate?: string;
}

/**
 * Checks that the crate's version is plugin.json's, runs `cargo build --release --target
 * wasm32-wasip2` on the plugin's crate (cargo's stderr inherited) and copies the component, found
 * in cargo's JSON output (so `CARGO_TARGET_DIR` and `build.target-dir` are honoured), to `out`.
 * Exits the process with 1 when the versions differ or cargo cannot run, with cargo's own status
 * when it fails; prints the size on stderr when done.
 */
export function buildBackend(options: BuildBackendOptions): void;
