// Loads the Monitor's five Dashboard panels (views/panels/*.ts) once, as the test file is collected,
// before any test's time limit starts. A test file, or panelShell.ts, imports it for its side effect:
// `import "./loadPanels.ts";`.
//
// The first import of a view also compiles every module it imports, which on a loaded machine can
// take long enough to time the file's first test out. Each test still imports its panel again after
// `vi.resetModules()`, a fresh instance whose modules are compiled already. The panels loaded here
// talk to a shell of their own that never sends `init`, so they do nothing.

import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/panels/health.ts");
await import("../views/panels/cpu.ts");
await import("../views/panels/memory.ts");
await import("../views/panels/disk.ts");
await import("../views/panels/alerts.ts");
await shell.settle();
