import { describe, expect, it } from "vitest";
import { SERVER_PACKAGES, serverCommands } from "../../scripts/dev-server-command.mjs";

describe("serverCommands", () => {
  const args = ["--data-dir", "C:/data", "--provider", "demo"];

  it("builds the server and the plugin runner before it runs the server", () => {
    const plan = serverCommands("", args);
    expect(SERVER_PACKAGES).toEqual(["papote-server", "papote-plugin-runner"]);
    expect(plan.build).toEqual(["cargo", ["build", "-q", "-p", "papote-server", "-p", "papote-plugin-runner"]]);
    expect(plan.run).toEqual(["cargo", ["run", "-q", "-p", "papote-server", "--", ...args]]);
  });

  it("builds nothing for a caller that gave its own executable", () => {
    const plan = serverCommands("C:/bin/papote-server.exe", args);
    expect(plan.build).toBeNull();
    expect(plan.run).toEqual(["C:/bin/papote-server.exe", args]);
    // Its own copy: the caller's list is not the one handed to spawn.
    expect(plan.run[1]).not.toBe(args);
  });
});
