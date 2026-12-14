import { describe, expect, expectTypeOf, it, vi } from "vitest";
import { workspaceLink } from "../src/links";
import type { RefusalCode } from "../src/protocol";
import { createView } from "../src/view/view";
import type { NavigateOptions } from "../src/view/viewTypes";
import { fakePort } from "./fakePort";

describe("navigate to a papote: address", () => {
  it("posts a workspaceLink, given alone or as route, as the route", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const link = workspaceLink(["files", "src", "main rs"], { line: "12" });
    v.navigate(link);
    v.navigate({ route: workspaceLink(["settings", "plugins", "demo"]), replace: true });
    v.navigate("/w/dev/wiki");
    expect(posted).toEqual([
      { t: "navigate", route: "papote:files/src/main%20rs?line=12" },
      { t: "navigate", route: "papote:settings/plugins/demo", replace: true },
      { t: "navigate", route: "/w/dev/wiki" },
    ]);
  });

  it("posts a worktree to show, alone or with a place, and null for the main checkout", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    v.navigate({ worktree: "fix-runner" });
    v.navigate({ worktree: null, replace: true });
    v.navigate({ path: ["src"], worktree: "fix-runner" });
    expect(posted).toEqual([
      { t: "navigate", worktree: "fix-runner" },
      { t: "navigate", worktree: null, replace: true },
      { t: "navigate", path: ["src"], worktree: "fix-runner" },
    ]);
  });

  it("types the string form and the refusal code", () => {
    expectTypeOf<Parameters<ReturnType<typeof createView>["navigate"]>[0]>().toEqualTypeOf<NavigateOptions | string>();
    expectTypeOf<"bad-navigate">().toExtend<RefusalCode>();
  });

  it("logs a bad-navigate refusal as a refused navigate", () => {
    const { port, shell } = fakePort();
    createView(port);
    const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
    shell({ t: "error", code: "bad-navigate", node: null, message: "navigate: \"papote:files/..\" is refused." });
    expect(logged).toHaveBeenCalledWith("Papote refused a navigate: bad-navigate: navigate: \"papote:files/..\" is refused.");
    logged.mockRestore();
  });
});
