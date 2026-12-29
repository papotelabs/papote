// The Dashboard's Diagnostics panel the language-server plugins (Rust, TypeScript) share: the view
// (`diagnosticsPanel()`, called by each plugin's `views/diagnostics.ts`), the answer's model and
// its words. Bundled into each plugin's view by esbuild; the backend half is the shared crate's
// `watch` (plugins/shared/language-server).

export { codeSpans, diagnosticsPanel } from "./panel.ts";
export { SHOWN, asAnswer, problemHref, problemKey, stateLook, type PanelAnswer, type Problem, type ServerState } from "./model.ts";
export { strings, type Key, type Strings } from "./strings.ts";
