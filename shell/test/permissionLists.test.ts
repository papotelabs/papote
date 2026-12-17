// The Granted and Blocked lists' words: where a granted item came from.

import { describe, expect, it } from "vitest";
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
