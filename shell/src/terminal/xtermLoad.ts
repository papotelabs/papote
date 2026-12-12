// xterm.js, its WebGL renderer, its Unicode 11 widths and its search (find), loaded the first time a terminal is drawn,
// so the shell's own bundle does not carry them (wiki: Frontend performance principles). Its
// stylesheet comes with it.

import "@xterm/xterm/css/xterm.css";
import { Terminal, type ITerminalOptions } from "@xterm/xterm";
import { Unicode11Addon } from "@xterm/addon-unicode11";

export { Terminal } from "@xterm/xterm";
export { WebglAddon } from "@xterm/addon-webgl";
export { SearchAddon } from "@xterm/addon-search";
export { addonSearcher } from "./findAddon";

/**
 * A terminal measuring characters as the core's emulator does (Unicode 11: most emoji take two
 * cells; xterm's default, Unicode 6, gives one), so both wrap lines alike. The Unicode addon needs
 * xterm's proposed API.
 */
export function createTerminal(options: ITerminalOptions): Terminal {
  const tm = new Terminal({ ...options, allowProposedApi: true });
  tm.loadAddon(new Unicode11Addon());
  tm.unicode.activeVersion = "11";
  return tm;
}
