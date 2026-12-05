// The series colours of the tab's charts, from the mockup (`.aide/mockups/monitor-plugin/styles.css`,
// `--k-*` and `--d-*`). The shell sends a view no theme colours (`init.theme.tokens` is empty), so
// these are fixed mid-tones that read on the light and the dark theme. Only charts use them: the
// rest of the tab takes the shell's tones.

import type { Kind } from "./answers.ts";

/** A process kind's colour. */
export const KIND_COLOR: Record<Kind, string> = {
  server: "#5b4fd6",
  agent: "#e0862e",
  lsp: "#1f8f9a",
  plugin: "#b5487a",
  terminal: "#3f9d58",
  other: "#a39b8e",
};

/** A disk category's colour (`disk`'s `key`), and `data` for the data folder as a whole. */
export const DISK_COLOR: Record<string, string> = {
  store: "#1f8f9a",
  "plugin-data": "#b5487a",
  plugins: "#5b4fd6",
  "claude-tmp": "#e0862e",
  logs: "#c9a227",
  other: "#a39b8e",
  worktrees: "#3f9d58",
  mockups: "#8fc79c",
  data: "#5b4fd6",
};

/** The colour of the CPU charts (the mockup draws them in the server's colour). */
export const CPU_COLOR = KIND_COLOR.server;
/** The colour of the memory charts drawn as one total. */
export const MEMORY_COLOR = KIND_COLOR.lsp;
/** What the rest of a drive holds (not Papote's), in a drive's bar. */
export const USED_ELSEWHERE = "#c8c2b8";
