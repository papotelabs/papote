// `@papote/plugin/provider`: what the views of a provider plugin (a tool whose CLI Papote detects,
// whose status feed and plan or sign-in the plugin shows on a tab and a Dashboard panel) have in
// common: the checks of the backend's answers, the reads of the sources, the services part, the
// refresher, the words' formats, and the tab's and the panel's life. A plugin keeps what is its
// own (its types' extra fields, its marks, its words, its sections) and passes it in.
// Runs in a view's Web Worker, like `@papote/plugin/view`.

export * from "./types.js";
export * from "./model.js";
export * from "./strings.js";
export * from "./shared.js";
export * from "./draw.js";
export * from "./layout.js";
export * from "./failed.js";
export * from "./cliCard.js";
export * from "./status.js";
export * from "./refresher.js";
export * from "./panel.js";
export * from "./tab.js";
