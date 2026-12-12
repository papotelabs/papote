// The window's console report (backend design: `windowConsole.report`): what its errors and
// warnings said, in batches, for the `papote.window_console` agent tool.

import type { WindowConsoleReportParams } from "@bindings/WindowConsoleReportParams";

export interface WindowConsoleMethods {
  /** 1 to 50 entries of one window (`window`: 1 to 64 of `[A-Za-z0-9_-]`); answers `{}`, `-32602` for a malformed batch. */
  "windowConsole.report": { params: WindowConsoleReportParams; result: unknown };
}
