// The error line's words for a folder that is no longer there: a Restart of a tab whose folder was
// deleted or moved (the core's `terminal.create: no folder <path>`) says so plainly, naming the folder.

import { describe, expect, it } from "vitest";
import { goneFolder } from "../views/errorline.ts";
import { backend, pressText, shell, start, tabs } from "./rig.ts";

const errorLine = () => shell.all("ui-text").filter((n) => n.props.tone === "danger").map((n) => shell.textOf(n).trim()).join("");
const keys = () => tabs().map((t) => t.props.key);

/** The core's refusal of a start in a folder that is gone. */
const NO_FOLDER = "terminal.create: no folder C:\\old\\qa";
const PLAIN = "Git Bash could not be restarted: its folder C:\\old\\qa is no longer there. Close this tab and open a new terminal.";

describe("the folder a refusal names", () => {
  it("is read from the core's text, with or without the backend's prefix, and from nothing else", () => {
    expect(goneFolder(new Error(NO_FOLDER))).toBe("C:\\old\\qa");
    expect(goneFolder(new Error("restart: terminal.create: no folder /home/me/old project"))).toBe("/home/me/old project");
    expect(goneFolder("terminal.create: no folder C:\\old\\qa  ")).toBe("C:\\old\\qa");
    expect(goneFolder(new Error("terminal.create: no folder "))).toBeNull();
    expect(goneFolder(new Error("terminal.create: the limit of 16 sessions is reached"))).toBeNull();
    expect(goneFolder(new Error("terminal.create: this workspace has no folder: give an absolute cwd (the person only)"))).toBeNull();
    expect(goneFolder(null)).toBeNull();
  });
});

describe("a tab whose folder is gone", () => {
  it("says so plainly when its restart after a server restart is refused", async () => {
    await start({}, (b) => {
      b.remember("t_50", "bash", "Git Bash", "C:\\old\\qa");
      b.refuseRestart = NO_FOLDER;
    });
    expect(keys()).toEqual(["t_50"]);
    expect(errorLine()).toBe(PLAIN);
    expect(shell.text()).not.toContain("terminal.create");
    expect(shell.all("ui-link")).toEqual([]);
  });

  it("says so plainly when the person's Restart is refused, and clears it once a restart works", async () => {
    await start({}, (b) => {
      b.remember("t_50", "bash", "Git Bash", "C:\\old\\qa");
      b.refuseRestart = NO_FOLDER;
    });
    await pressText("ui-button", "Restart");
    expect(errorLine()).toBe(PLAIN);
    backend.refuseRestart = null;
    await pressText("ui-button", "Restart");
    expect(errorLine()).toBe("");
  });

  it("says so plainly when a new terminal cannot start in it", async () => {
    await start();
    shell.handlers.create = () => {
      throw new Error(NO_FOLDER);
    };
    await pressText("ui-button", "New terminal");
    expect(errorLine()).toBe("The terminal could not be started: its folder C:\\old\\qa is no longer there.");
  });
});
