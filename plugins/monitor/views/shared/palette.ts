// The series colours of the tab's charts, as places in the lib's categorical palette (`CHART_PALETTE`
// of `@papote/plugin`: 0 purple, 1 orange, 2 teal, 3 pink, 4 green, 5 gold, 6 blue, 7 grey). The shell
// paints each with the colour of the current theme, so the charts read on light and dark with no
// colour kept here. Only charts use them: the rest of the tab takes the shell's tones.

import type { ChartColor } from "@papote/plugin/view";
import type { Kind } from "./answers.ts";

/** A process kind's colour. */
export const KIND_COLOR: Record<Kind, ChartColor> = {
  server: 0,
  agent: 1,
  lsp: 2,
  plugin: 3,
  terminal: 4,
  other: 7,
};

/** A disk category's colour (`disk`'s `key`), and `data` for the data folder as a whole. */
export const DISK_COLOR: Record<string, ChartColor> = {
  store: 2,
  "plugin-data": 3,
  plugins: 0,
  "claude-tmp": 1,
  logs: 5,
  other: 7,
  worktrees: 4,
  mockups: 6,
  data: 0,
};

/** The colour of the CPU charts (the mockup draws them in the server's colour). */
export const CPU_COLOR = KIND_COLOR.server;
/** The colour of the memory charts drawn as one total. */
export const MEMORY_COLOR = KIND_COLOR.lsp;
/** What the rest of a drive holds (not Papote's), in a drive's bar. */
export const USED_ELSEWHERE: ChartColor = 7;
