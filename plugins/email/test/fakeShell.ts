// A stand-in for the shell, to run this plugin's tab in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers.

import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }
}
