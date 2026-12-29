// `sandboxRefusal`: a host the sandbox refused, told apart from any other failure by the runner's
// words, whatever stands before them; a refused secret is none.

import { describe, expect, it } from "vitest";
import { SANDBOX_REFUSED, sandboxRefusal } from "../src/index.js";

describe("sandboxRefusal", () => {
  it("reads a host that is not in the plugin's network grant, anywhere in the text, without its scheme and port", () => {
    const why = `${SANDBOX_REFUSED}https://status.openai.com:443 is not in the plugin's network grant`;
    expect(sandboxRefusal(why)).toEqual({ cause: "not-in-grant", host: "status.openai.com" });
    expect(sandboxRefusal(`Could not read the service status: ${why}.`)).toEqual({ cause: "not-in-grant", host: "status.openai.com" });
    expect(sandboxRefusal(`${SANDBOX_REFUSED}http://[::1]:8080 is not in the plugin's network grant`)).toEqual({ cause: "not-in-grant", host: "[::1]" });
  });

  it("reads a host the person declined or blocked", () => {
    expect(sandboxRefusal(`${SANDBOX_REFUSED}the person declined: network:https://api.mistral.ai`)).toEqual({ cause: "not-granted", host: "api.mistral.ai" });
    expect(sandboxRefusal(`${SANDBOX_REFUSED}blocked by the person: network:https://status.openai.com`)).toEqual({ cause: "blocked", host: "status.openai.com" });
  });

  it("is none for another failure, a refused secret, a locked store or a secret with no value", () => {
    expect(sandboxRefusal("connection refused")).toBeNull();
    expect(sandboxRefusal("https://a.example:443 is not in the plugin's network grant")).toBeNull();
    expect(sandboxRefusal(`${SANDBOX_REFUSED}blocked by the person: secret:openai/key`)).toBeNull();
    expect(sandboxRefusal(`${SANDBOX_REFUSED}the secret store is locked`)).toBeNull();
    expect(sandboxRefusal(`${SANDBOX_REFUSED}the secret openai/key has no value`)).toBeNull();
  });
});
