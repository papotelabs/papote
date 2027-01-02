// @vitest-environment jsdom
// A finished tool call's row (ui/dock/ToolStep.tsx): its name in words with the raw id as tooltip, a
// disclosure that shows the input and the result (cut, with Show all), a failure's reason on the row
// with Investigate, a declined call's neutral mark without Investigate, and a `papote.confirm` the
// approval level let through, with the action it went ahead with.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import type { ToolResult } from "../src/state/command";
import { CAP_CHARS } from "../src/state/toolSteps";
import { DeclinedContext } from "../src/ui/dock/declinedContext";
import { ToolStep, stepState } from "../src/ui/dock/ToolStep";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(tool: string, input: unknown, result: ToolResult | undefined, declined = false): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(DeclinedContext.Provider, {
    value: () => declined,
    get children() {
      return createComponent(ToolStep, { callId: "call_1", tool, input, result, conversation: "c_1" });
    },
  }), host);
  return host;
}

const result = (content: string, isError = false): ToolResult => ({ type: "toolResult", toolCallId: "call_1", content, isError });
const toggle = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="tool-details"]');

describe("a finished tool call", () => {
  it("names the tool in words, the raw id in its tooltip, and opens to its input and result", () => {
    const host = mount("files.read", { path: "a.txt" }, result("hello"));
    const button = toggle(host);
    expect(host.querySelector("[data-tool-name]")?.textContent).toBe("Files · read");
    expect(button?.title).toBe("files.read");
    expect(button?.getAttribute("aria-expanded")).toBe("false");
    expect(host.querySelector("[data-step-details]")).toBeNull();
    button?.click();
    expect(button?.getAttribute("aria-expanded")).toBe("true");
    const details = host.querySelector("[data-step-details]");
    expect(details?.id).toBe(button?.getAttribute("aria-controls"));
    expect(details?.querySelector("code")?.textContent).toBe("files.read");
    expect(details?.querySelector('[data-step-part="input"] pre')?.textContent).toBe('{\n  "path": "a.txt"\n}');
    expect(details?.querySelector('[data-step-part="result"] pre')?.textContent).toBe("hello");
    // A Tab stop so the keys scroll a long text, a group named by its part's heading.
    const pre = details?.querySelector<HTMLElement>('[data-step-part="result"] pre');
    expect(pre?.getAttribute("tabindex")).toBe("0");
    expect(pre?.getAttribute("role")).toBe("group");
    const named = details?.querySelector(`[id="${pre?.getAttribute("aria-labelledby") ?? "none"}"]`);
    expect(named?.parentElement?.getAttribute("data-step-part")).toBe("result");
    expect(named?.textContent).not.toBe("");
    button?.click();
    expect(host.querySelector("[data-step-details]")).toBeNull();
  });

  it("cuts a long result, Show all reveals the rest and Show less cuts it again", () => {
    const long = "z".repeat(CAP_CHARS + 50);
    const host = mount("files.read", undefined, result(long));
    toggle(host)?.click();
    const pre = () => host.querySelector('[data-step-part="result"] pre');
    expect(pre()?.textContent).toHaveLength(CAP_CHARS);
    expect(host.querySelector('[data-step-part="input"]')?.textContent).toContain("No input");
    const all = host.querySelector<HTMLButtonElement>('[data-step-part="result"] [data-action="show-all"]');
    expect(all?.textContent).toBe(`Show all (${new Intl.NumberFormat("en").format(CAP_CHARS + 50)} characters)`);
    all?.click();
    expect(pre()?.textContent).toHaveLength(CAP_CHARS + 50);
    expect(all?.textContent).toBe("Show less");
    expect(all?.getAttribute("aria-expanded")).toBe("true");
  });

  it("says why a failed call failed, on its row, with Investigate", () => {
    const host = mount("files.read", { path: "x" }, result("unknown tool: files.read\nstack", true));
    const row = host.querySelector<HTMLElement>("[data-step]");
    expect(row?.dataset.step).toBe("failed");
    expect(host.querySelector("[data-step-why]")?.textContent).toBe("unknown tool: files.read");
    expect(row?.textContent).toContain("Investigate");
  });

  it("marks a declined call – Declined, never failed, without Investigate or a reason", () => {
    const host = mount("papote.request_permission", {}, result("Declined by the person.", true), true);
    const row = host.querySelector<HTMLElement>("[data-step]");
    expect(row?.dataset.step).toBe("declined");
    expect(row?.textContent).toContain("–");
    expect(row?.textContent).toContain("Declined");
    expect(row?.textContent).not.toContain("Investigate");
    expect(host.querySelector("[data-step-why]")).toBeNull();
  });

  it("shows a papote.confirm the approval level let through, with its action", () => {
    const host = mount("papote.confirm", { action: "Delete the build folder" }, result("Confirmed. (Not asked: this conversation's approval level does not ask for this.)"));
    const line = host.querySelector("[data-went-ahead]");
    expect(line?.textContent).toBe("✓ Went ahead (approval level): Delete the build folder");
    expect(line?.querySelector("b")?.textContent).toBe("Delete the build folder");
  });

  it("shows no such line for a papote.confirm that was asked", () => {
    const host = mount("papote.confirm", { action: "Push" }, result("Confirmed."));
    expect(host.querySelector("[data-went-ahead]")).toBeNull();
  });
});

describe("stepState", () => {
  it("is declined before anything else, then waiting, failed or done", () => {
    expect(stepState(result("x", true), true)).toBe("declined");
    expect(stepState(undefined, true)).toBe("declined");
    expect(stepState(undefined)).toBe("waiting");
    expect(stepState(result("x", true))).toBe("failed");
    expect(stepState(result("x"))).toBe("done");
  });
});
