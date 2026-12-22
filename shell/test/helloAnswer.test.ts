import { describe, expect, it } from "vitest";
import { MalformedHello, askHello, readHello } from "../src/api/helloAnswer";

describe("readHello", () => {
  it("reads a well-formed answer as it came, a host being optional", () => {
    expect(readHello({ api: 1, server: "0.1.0" })).toEqual({ api: 1, server: "0.1.0" });
    expect(readHello({ api: 1, server: "0.1.0", host: "box" })).toEqual({ api: 1, server: "0.1.0", host: "box" });
  });

  it.each([null, "1", 3, { server: "x" }, { api: "1", server: "x" }, { api: 1 }, { api: 1, server: "x", host: 5 }])("refuses %j", (value) => {
    expect(readHello(value)).toBeNull();
  });
});

describe("askHello", () => {
  it("rejects with MalformedHello on an unreadable answer", async () => {
    await expect(askHello(() => Promise.resolve({ nope: true }))).rejects.toBeInstanceOf(MalformedHello);
  });

  it("answers the result of a good one", async () => {
    await expect(askHello(() => Promise.resolve({ api: 2, server: "s", host: null }))).resolves.toEqual({ api: 2, server: "s", host: null });
  });
});
