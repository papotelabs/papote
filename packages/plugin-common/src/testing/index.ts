// Test kit for plugins: a stand-in for the shell, to run a plugin's views in vitest.

export { FakeShell } from "./fakeShell.ts";
export type { ConfigHost, Handler, Message, Node, Props, ShellRecord, WireNode } from "./fakeShell.ts";
