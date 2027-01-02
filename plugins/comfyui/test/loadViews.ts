// Loads the tab and the card once, as the test file is collected, before any test's time limit
// starts: the first import compiles every module they import. Each test imports its view again
// after `vi.resetModules()`. The views loaded here talk to a shell that never sends `init`.

import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/tab.ts");
await import("../views/card.ts");
await shell.settle();
