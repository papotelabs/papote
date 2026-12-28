// What the MCP add and edit forms check before anything is sent (state/mcpDraftCheck.ts), by the
// server's own rules, and what the add flow does with it beyond what mcpFormDrawn.test.ts shows
// through the drawn form (every problem at its field on Test, Add and on leaving an edited field).

import type { McpLinkView } from "@bindings/McpLinkView";
import { describe, expect, it } from "vitest";
import { createMcpAddFlow } from "../src/state/mcpAddFlow";
import { draftProblems, fieldProblem, firstProblem, isChecked, type CheckedField, type DraftProblem } from "../src/state/mcpDraftCheck";
import { EMPTY_FIELDS, type DraftFields } from "../src/state/mcpLinkRules";
import { problemText } from "../src/ui/settings/mcp/mcpStrings";

const fields = (over: Partial<DraftFields> = {}): DraftFields => ({ ...EMPTY_FIELDS, name: "Linear", id: "linear", url: "https://mcp.linear.app/mcp", ...over });
const TAKEN = ["files", "linear"];

/** A field, the problem (null: none) and texts that have it. */
const CASES: readonly (readonly [CheckedField, DraftProblem | null, readonly string[]])[] = [
  ["name", "name.empty", ["  "]],
  ["name", "name.long", ["x".repeat(61)]],
  ["name", "name.plain", ["two\nlines", `right\u{202E}left`]],
  ["name", null, ["é".repeat(60), "  Linear docs  "]],
  ["id", "id.empty", [""]],
  ["id", "id.shape", ["Bad ID With Spaces!", "9lives", "a".repeat(25)]],
  ["id", "id.reserved", ["papote", "add"]],
  ["id", "id.taken", ["linear"]],
  ["id", null, ["a".repeat(24), "linear-2"]],
  ["url", "url.empty", [" "]],
  ["url", "url.notAddress", ["example.com/mcp", "https://"]],
  ["url", "url.long", [`https://x.example/${"a".repeat(2000)}`]],
  ["url", "url.credentials", ["https://user:pw@example.com/mcp", "https://user@example.com/mcp"]],
  ["url", "url.query", ["https://example.com/mcp?key=1", "https://example.com/mcp#top", "https://example.com/mcp?"]],
  ["url", "url.scheme", ["ftp://example.com/mcp"]],
  ["url", "url.httpLocal", ["http://example.com/mcp", "http://192.168.1.20/mcp", "http://[::]/mcp", "http://[::808:808]/mcp", "http://[::ffff:192.168.1.20]/mcp", "http://[2002:808:808::]/mcp", "http://[2001:db8::7f00:1]/mcp"]],
  // A 127.x carried in IPv6, in every form the server reads as IPv4: IPv4-compatible, mapped, NAT64, 6to4, Teredo (inverted).
  ["url", null, ["http://[::127.0.0.1]:3000/mcp", "http://[::ffff:127.0.0.1]/mcp", "http://[64:ff9b::7f00:1]/mcp", "http://[2002:7f00:1::]/mcp", "http://[2001:0:1:2:3:4:80ff:fffe]/mcp"]],
  // https anywhere (an address on the network is left to the server's confirmation), http to this computer alone.
  ["url", null, ["https://mcp.linear.app/mcp", "https://192.168.1.20/mcp", "https://10.0.0.5:8443/mcp", "http://127.0.0.1:9/mcp", "http://localhost:3000/mcp", "http://LOCALHOST/mcp", "http://[::1]:8080/mcp", "http://127.8.9.1/mcp"]],
];

describe("a field as typed", () => {
  it.each(CASES)("the %s: %s", (field, problem, texts) => {
    for (const text of texts) expect(fieldProblem(field, fields({ [field]: text }), TAKEN), text).toBe(problem);
  });

  it("the ID is not checked when it is fixed (Edit)", () => {
    expect(fieldProblem("id", fields({ id: "Not An Id" }), null)).toBeNull();
    expect(draftProblems(fields({ id: "", name: "" }), null)).toEqual({ name: "name.empty" });
  });
});

describe("the whole draft", () => {
  it("names every field's problem at once, and the first field with one", () => {
    const found = draftProblems(fields({ name: "", id: "Bad", url: "nope" }), []);
    expect(found).toEqual({ name: "name.empty", id: "id.shape", url: "url.notAddress" });
    expect(firstProblem(found)).toBe("name");
    expect(firstProblem({ url: "url.empty" })).toBe("url");
    expect(firstProblem(draftProblems(fields(), []))).toBeNull();
  });

  it("knows which fields it checks", () => {
    expect(isChecked("url")).toBe(true);
    expect(isChecked("headerName")).toBe(false);
  });

  it("has a sentence for each problem, naming the ID where it helps", () => {
    expect(problemText("id.taken", { id: " linear " })).toBe("Another server already has the ID linear. Choose another.");
    expect(problemText("id.shape", { id: "" })).toBe("Use 1 to 24 lower-case letters, digits and -, starting with a letter.");
    expect(problemText("url.httpLocal", { id: "" })).toContain("https://");
  });
});

describe("the add flow's own check", () => {
  const flowWith = (taken: readonly string[]) => createMcpAddFlow({
    test: () => Promise.reject(new Error("nothing is sent here")),
    add: (draft) => Promise.resolve({ id: draft.id } as McpLinkView),
    enable: (_ws, link) => Promise.resolve({ id: link } as McpLinkView),
    locked: () => false,
    messageOf: String,
    taken: () => taken,
    problemText,
  }, "dev");

  it("says nothing on leaving a field it does not check", () => {
    const flow = flowWith([]);
    flow.setField("headerName", "");
    flow.leaveField("headerName");
    expect({ ...flow.state.errors }).toEqual({});
  });

  it("forgets what was said of the ID when the name it follows changes", () => {
    const flow = flowWith(["docs"]);
    flow.setField("name", "Docs");
    expect(flow.check()).toBe("id");
    expect(flow.state.errors.id).toContain("already has the ID docs");
    flow.setField("name", "Docs two");
    expect(flow.state.fields.id).toBe("docs-two");
    expect(flow.state.errors.id).toBeUndefined();
  });
});
