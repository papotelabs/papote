// The editor's live check: asked once typing pauses, a late answer never replacing a newer one nor
// reaching another workspace, the fix offered only when the core finds it valid, and a check that
// could not run told apart from a template error.

import type { PresetChange } from "@bindings/PresetChange";
import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PreparedCheckParams, PreparedCheckResult } from "../src/api/preparedWire";
import { CHECK_DELAY_MS, createTemplateCheck, type TemplateCheck } from "../src/state/preparedCheck";

const valid = (env: string[] = []): PreparedCheckResult => ({ status: "valid", uses: { env, papote: [], fact: [], input: [] }, needsDialog: env.length > 0, needs: [] });

interface Pending { params: PreparedCheckParams; resolve: (r: PreparedCheckResult) => void; reject: (e: unknown) => void }

function setup(answer?: (params: PreparedCheckParams) => PreparedCheckResult | Error) {
  const pending: Pending[] = [];
  const request = vi.fn((params: PreparedCheckParams) => {
    const a = answer?.(params);
    if (a instanceof Error) return Promise.reject(a);
    if (a !== undefined) return Promise.resolve(a);
    return new Promise<PreparedCheckResult>((resolve, reject) => { pending.push({ params, resolve, reject }); });
  });
  const [workspace, setWorkspace] = createSignal("dev");
  const [prompt, setPrompt] = createSignal<string | null>("Hi");
  let check: TemplateCheck | undefined;
  const dispose = createRoot((d) => {
    check = createTemplateCheck({
      workspace,
      key: prompt,
      draft: (): PresetChange => ({ prompt: prompt() ?? "" }),
      preset: () => "own.1",
      request,
    });
    return d;
  });
  if (!check) throw new Error("no check");
  return { check, request, pending, setWorkspace, setPrompt, dispose };
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

describe("the live check", () => {
  it("waits for typing to pause, then asks the core once with the draft", async () => {
    const t = setup(() => valid(["USER"]));
    expect(t.check.state().status).toBe("checking");
    t.setPrompt("Hi {{ env.USER }}");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS - 1);
    expect(t.request).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(t.request).toHaveBeenCalledTimes(1);
    expect(t.request).toHaveBeenCalledWith({ workspace: "dev", preset: "own.1", draft: { prompt: "Hi {{ env.USER }}" } });
    await vi.waitFor(() => { expect(t.check.valid()?.uses.env).toEqual(["USER"]); });
    t.dispose();
  });

  it("drops a late answer to an older draft", async () => {
    const t = setup();
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    t.setPrompt("Hi again");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    expect(t.pending).toHaveLength(2);
    t.pending[1]?.resolve(valid());
    await vi.waitFor(() => { expect(t.check.valid()?.key).toBe("Hi again"); });
    t.pending[0]?.resolve({ status: "failed", line: 1, message: "old" });
    await vi.advanceTimersByTimeAsync(0);
    expect(t.check.state().status).toBe("valid");
    t.dispose();
  });

  it("drops an answer for another workspace, and asks again for the new one", async () => {
    const t = setup();
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    t.setWorkspace("other");
    t.pending[0]?.resolve(valid());
    await vi.advanceTimersByTimeAsync(0);
    expect(t.check.valid()).toBeNull();
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    expect(t.pending[1]?.params.workspace).toBe("other");
    t.dispose();
  });

  it("is idle, and asks nothing, while the form cannot be checked", async () => {
    const t = setup();
    t.setPrompt(null);
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS * 2);
    expect(t.request).not.toHaveBeenCalled();
    expect(t.check.state()).toEqual({ status: "idle" });
    t.dispose();
  });

  it("offers closing the block only when the core finds the fixed text valid", async () => {
    const t = setup((p) => (p.draft.prompt?.endsWith("{% endif %}") === true ? valid() : { status: "failed", line: 2, message: "unexpected end of input" }));
    t.setPrompt("a\n{% if x %}b");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    await vi.waitFor(() => { expect(t.check.state()).toMatchObject({ status: "failed", line: 2, fix: "{% endif %}" }); });
    expect(t.request).toHaveBeenLastCalledWith(expect.objectContaining({ draft: { prompt: "a\n{% if x %}b{% endif %}" } }));
    // A failure no closing tag fixes offers none.
    t.setPrompt("{{ nope(");
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    await vi.waitFor(() => { expect(t.check.state()).toMatchObject({ status: "failed", fix: null, message: "unexpected end of input" }); });
    t.dispose();
  });

  it("tells a check that could not run from a template error, and retries at once", async () => {
    let down = true;
    const t = setup(() => (down ? new Error("not connected") : valid()));
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS);
    await vi.waitFor(() => { expect(t.check.state()).toMatchObject({ status: "unreachable", message: "not connected" }); });
    down = false;
    t.check.retry();
    await vi.advanceTimersByTimeAsync(0);
    await vi.waitFor(() => { expect(t.check.state().status).toBe("valid"); });
    t.dispose();
  });

  it("asks nothing once disposed", async () => {
    const t = setup();
    t.dispose();
    await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS * 2);
    expect(t.request).not.toHaveBeenCalled();
  });
});
