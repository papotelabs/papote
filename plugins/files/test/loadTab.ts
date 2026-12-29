// Loads the tab view (views/tab.ts) once, as the test file is collected, before any test's time
// limit starts. A test file imports it for its side effect: `import "./loadTab.ts";`.
//
// The first import of the view also compiles every module it imports: about 0.6 s on a quiet
// machine against 20 ms for the next ones, and on a loaded Windows runner long enough to time the
// file's first test out. Each test still imports the view again after `vi.resetModules()`, a fresh
// instance whose modules are compiled already. The view loaded here talks to a shell of its own,
// never `init`ed, so it does nothing.

import { FakeShell } from "./fakeShell.ts";

new FakeShell().install();
await import("../views/tab.ts");
