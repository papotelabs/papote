// Loads the Diagnostics panel (views/diagnostics.ts) once, as the test file is collected, before any
// test's time limit starts. A test file imports it for its side effect: `import "./loadDiagnostics.ts";`.
//
// The first import of a view also compiles every module it imports, which on a loaded machine can
// take long enough to time the first test that starts the panel out. Each test still imports the
// view again after `vi.resetModules()`, a fresh instance whose modules are compiled already. The view
// loaded here talks to a shell of its own that never sends `init`, so it does nothing.

import { FakeShell } from "@papote/plugin-common/testing";

const shell = new FakeShell();
shell.install();
await import("../views/diagnostics.ts");
await shell.settle();
