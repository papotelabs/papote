// Loads the tab and the panel once, as the test file is collected, before any test's time limit
// starts: a test file imports it for its side effect. The first import of a view also compiles
// every module it imports, which on a loaded machine can take long enough to time out the file's
// first test. Each test imports the view again after `vi.resetModules()`. The views loaded here
// talk to a shell of their own that never sends `init`, so they do nothing.

import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/tab.ts");
await import("../views/panel.ts");
await shell.settle();
