// Loads the tab view (views/tab.ts) once, as the test file is collected, before any test's time
// limit starts. A test file imports it for its side effect: `import "./loadTab.ts";`.
//
// The first import of the view also compiles every module it imports: about 0.6 s on a quiet
// machine against 20 ms for the next ones, and on a loaded Windows runner long enough to time the
// file's first test out. Each test still imports the view again after `vi.resetModules()`, a fresh
// instance whose modules are compiled already. The view loaded here talks to a shell of its own,
// never `init`ed, so it draws and asks nothing.
//
// The tab builds its page as its module runs, and the Explorer's decorations poller then waits
// 30 s for its first read (views/decorations.ts). Here it would read through whichever shell a
// later test installed: the view is loaded under fake timers and that wait dropped. A view not
// `init`ed takes no `hidden` or `dispose` that would stop it.

import { vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

new FakeShell().install();
vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
try {
  await import("../views/tab.ts");
  vi.clearAllTimers();
} finally {
  vi.useRealTimers();
}
