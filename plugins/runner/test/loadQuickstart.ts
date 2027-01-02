// Loads the Quick start panel (views/panel/quickstart.ts) once, as the test file is collected,
// before any test's time limit starts. A test file imports it for its side effect:
// `import "./loadQuickstart.ts";`.
//
// The first import of a view also compiles every module it imports, which on a loaded machine can
// take long enough to time the file's first test out. Each test still imports the view again after
// `vi.resetModules()`, a fresh instance whose modules are compiled already. The view loaded here
// talks to a shell of its own that never sends `init`, so its poller never starts.

import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/panel/quickstart.ts");
await shell.settle();
