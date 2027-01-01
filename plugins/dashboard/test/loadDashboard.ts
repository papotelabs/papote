// Loads the Dashboard tab (views/dashboard.ts) once, as the test file is collected, before any
// test's time limit starts. A test file imports it for its side effect: `import "./loadDashboard.ts";`.
//
// The first import of a view also compiles every module it imports, which on a loaded machine can
// take long enough to time the file's first test out. Each test still imports the view again after
// `vi.resetModules()`, a fresh instance whose modules are compiled already. The view loaded here
// talks to a shell of its own that never sends `init`, so it does nothing.
//
// After each test, the view it started is stopped, as the shell stops a view whose tab is left: what
// it still had to keep (a draft's last keystrokes, written 300 ms later) goes to its own shell, never
// to the next test's.

import { afterEach, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";

const shell = new FakeShell();
shell.install();
await import("../views/dashboard.ts");
await shell.settle();

afterEach(async () => {
  const last = FakeShell.installed;
  if (last === null || last === shell) return;
  // A test that faked the timers is over: the stop is delivered on the real ones.
  vi.useRealTimers();
  last.post({ t: "dispose" });
  await last.settle();
});
