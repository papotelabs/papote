// The Granted and Blocked lists' words and what a change of Papote's own list sends.

import { describe, expect, it } from "vitest";
import { coreChangeOf } from "../src/state/coreGrant";
import { originWords } from "../src/state/permissionWords";

describe("where a granted item came from", () => {
  const name = (id: string) => (id === "never" ? "Never ask" : id);

  it("says the plugin, you, or a level in a conversation", () => {
    expect(originWords(undefined, name)).toBe("Requested by the plugin");
    expect(originWords({ by: "requested" }, name)).toBe("Requested by the plugin");
    expect(originWords({ by: "person" }, name)).toBe("Added by you");
    expect(originWords({ by: "level", level: "never", conversation: "c_1" }, name)).toBe("Added by Never ask in a conversation");
    expect(originWords({ by: "level", level: "mine" }, name)).toBe("Added by mine");
  });
});

describe("a change of Papote's own list", () => {
  it("names programs and hosts by their names, and blocks and unblocks by item", () => {
    expect(coreChangeOf({ remove: ["program:cargo", "network:https://a.org"] })).toEqual({
      removePrograms: ["cargo"],
      removeNetwork: ["https://a.org"],
    });
    expect(coreChangeOf({ block: ["program:docker"] })).toEqual({ block: ["program:docker"] });
    expect(coreChangeOf({ unblock: ["program:*"] })).toEqual({ unblock: ["program:*"] });
    expect(coreChangeOf({})).toEqual({});
  });
});
