// @vitest-environment jsdom
// A page view's `ctx.proposeConversation` (plugins/pageRuntime.ts): the worker view's checks and
// refusals, its press heard by the runtime's own listeners on the view's host and shadow root,
// one proposal per press, within ACT_GESTURE_MS.

import { ACT_GESTURE_MS, type ProposeOptions } from "@papote/plugin";
import type { PageContext } from "@papote/plugin/page";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure } from "../src/api/rpc";
import { PageRuntime, type PageDeps } from "../src/plugins/pageRuntime";
import type { ViewAskDeps } from "../src/plugins/viewAsks";

const ASK: ProposeOptions = { agent: "assistant", task: "Coach this session", title: "Coach" };

/** A page view whose root holds a button and a field; jsdom makes no trusted event, so the test marks its own. */
async function mounted(over: Partial<PageDeps> = {}) {
  let now = 5000;
  const trusted = new WeakSet<Event>();
  const propose = vi.fn<ViewAskDeps["propose"]>(() => Promise.resolve({ conversation: "c_new" }));
  const asks: ViewAskDeps = { propose, notify: () => Promise.resolve(), start: () => Promise.resolve({ started: [] }), watchTurns: () => () => undefined };
  let ctx: PageContext | null = null;
  let root: ShadowRoot | null = null;
  const deps: PageDeps = {
    load: () => Promise.resolve(""),
    moduleUrl: () => "blob:papote/1",
    importModule: () => Promise.resolve({
      mount: (r: ShadowRoot, c: PageContext) => {
        r.append(document.createElement("button"), document.createElement("input"));
        root = r;
        ctx = c;
      },
    }),
    call: () => Promise.resolve(null),
    plugin: "coach",
    workspace: "dev",
    asks,
    acts: { grant: () => undefined, trusted: (e) => trusted.has(e), now: () => now },
    warn: () => undefined,
    ...over,
  };
  const rt = new PageRuntime(deps, { slot: "shell.tab", context: { tab: "coach" } });
  document.body.append(rt.host);
  await rt.start();
  const shadow = root as unknown as ShadowRoot;
  const view = ctx as unknown as PageContext;
  /** Dispatches `type` on `target` (the view's button by default), the person's own unless `isTrusted` is false. */
  const press = (type = "click", target: EventTarget = shadow.querySelector("button") as HTMLElement, isTrusted = true, during?: () => void) => {
    const e = new Event(type, { bubbles: true, composed: type !== "change" });
    if (isTrusted) trusted.add(e);
    if (during) target.addEventListener(type, during, { once: true });
    target.dispatchEvent(e);
  };
  /** Proposes `ask` from inside the handler of a press. */
  const proposeOnPress = (ask: unknown = ASK, type = "click") => {
    let answer: Promise<unknown> = Promise.resolve();
    press(type, undefined, true, () => { answer = view.proposeConversation(ask as ProposeOptions); });
    return answer;
  };
  return { rt, view, shadow, press, proposeOnPress, propose, later: (ms: number) => { now += ms; } };
}

const refused = (code: string | number): unknown => expect.objectContaining({ name: "CallError", code });

describe("a page view's proposeConversation", () => {
  it("proposes on the person's press inside the view, the workspace and plugin the shell's own", async () => {
    const { proposeOnPress, propose } = await mounted();
    await expect(proposeOnPress()).resolves.toEqual({ conversation: "c_new" });
    expect(propose).toHaveBeenCalledWith(ASK);
  });

  it("is refused no-gesture without a press, after an untrusted one, after one outside the view, and 1001 ms after one", async () => {
    const { view, press, propose, later } = await mounted();
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused("no-gesture"));
    press("click", undefined, false);
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused("no-gesture"));
    press("click", document.body);
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused("no-gesture"));
    press("click");
    later(ACT_GESTURE_MS + 1);
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused("no-gesture"));
    expect(propose).not.toHaveBeenCalled();
  });

  it("proposes once per press: a second call, or the click that follows a pointerdown, is refused", async () => {
    const { view, press, proposeOnPress, propose, later } = await mounted();
    press("click");
    await expect(view.proposeConversation(ASK)).resolves.toEqual({ conversation: "c_new" });
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused("no-gesture"));
    later(2000);
    press("pointerdown");
    await expect(view.proposeConversation(ASK)).resolves.toEqual({ conversation: "c_new" });
    later(80);
    await expect(proposeOnPress()).rejects.toEqual(refused("no-gesture"));
    later(2000);
    await expect(proposeOnPress()).resolves.toEqual({ conversation: "c_new" });
    expect(propose).toHaveBeenCalledTimes(3);
  });

  it("hears a change inside the shadow root, which does not leave it", async () => {
    const { shadow, press, view } = await mounted();
    press("change", shadow.querySelector("input") as HTMLElement);
    await expect(view.proposeConversation(ASK)).resolves.toEqual({ conversation: "c_new" });
  });

  it("refuses invalid input before anything is sent, keeping the press", async () => {
    const { view, press, propose } = await mounted();
    press("click");
    for (const bad of [null, { agent: "", task: "x" }, { agent: "a", task: "x".repeat(20_001) }, { agent: "a", task: "x", title: "two\nlines" }, { agent: "a", task: "x", title: "t".repeat(121) }, { agent: "a", task: "x", workingFolder: "" }]) {
      await expect(view.proposeConversation(bad as unknown as ProposeOptions)).rejects.toEqual(refused("invalid"));
    }
    expect(propose).not.toHaveBeenCalled();
    await expect(view.proposeConversation(ASK)).resolves.toEqual({ conversation: "c_new" });
  });

  it("is refused no-workspace outside a workspace, and disposed once the view went", async () => {
    const outside = await mounted({ workspace: "" });
    outside.press("click");
    await expect(outside.view.proposeConversation(ASK)).rejects.toEqual(refused("no-workspace"));
    const gone = await mounted();
    gone.rt.dispose();
    gone.press("click", gone.rt.host);
    await expect(gone.view.proposeConversation(ASK)).rejects.toEqual(refused("disposed"));
  });

  it("passes on the core's refusal as a CallError of its code", async () => {
    const limit = new RpcFailure({ code: -32001, message: "Too many proposals." });
    const { view, press } = await mounted({ asks: { propose: () => Promise.reject(limit), notify: () => Promise.resolve(), start: () => Promise.resolve({ started: [] }), watchTurns: () => () => undefined } });
    press("click");
    await expect(view.proposeConversation(ASK)).rejects.toEqual(refused(-32001));
  });
});
