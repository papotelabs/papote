// Loads the Mammouth tab and panel (views/mammouth.ts, views/panel.ts) once, as the test file is
// collected, before any test's time limit starts. A test file imports it for its side effect:
// `import "./loadViews.ts";`.
//
// The first import of a view also compiles every module it imports, which on a loaded machine can
// take long enough to time the file's first test out. Each test still imports its view again after
// `vi.resetModules()`, a fresh instance whose modules are compiled already. The views loaded here
// talk to a shell of their own that never sends `init`, so they do nothing.

import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/mammouth.ts");
await import("../views/panel.ts");
await shell.settle();
