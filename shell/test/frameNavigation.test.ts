// @vitest-environment jsdom
// A render frame that navigates away (a second `load`) is dropped: it gets no more `draw` posts and
// its messages are not heard (plugins/frameHost.ts `mountIframe`).

import { afterEach, describe, expect, it, vi } from "vitest";
import { mountIframe } from "../src/plugins/frameHost";

afterEach(() => { document.body.innerHTML = ""; });

describe("a render frame", () => {
  function mounted() {
    const heard = vi.fn();
    const port = mountIframe("http://papote-frame.localhost/", heard);
    const iframe = document.querySelector("iframe");
    if (iframe === null || iframe.contentWindow === null) throw new Error("no frame in the page");
    const posted = vi.spyOn(iframe.contentWindow, "postMessage").mockImplementation(() => undefined);
    const say = (data: unknown) => window.dispatchEvent(new MessageEvent("message", { data, origin: "null", source: iframe.contentWindow }));
    return { port, iframe, posted, heard, say };
  }

  it("gets posts and is heard while it holds the loader's document (one load)", () => {
    const { port, iframe, posted, heard, say } = mounted();
    iframe.dispatchEvent(new Event("load"));
    port.post({ t: "draw" });
    say({ t: "ready" });
    expect(posted).toHaveBeenCalledTimes(1);
    expect(heard).toHaveBeenCalledWith({ t: "ready" });
    port.remove();
  });

  it("is dropped at its second load: no further post, nothing heard", () => {
    const { port, iframe, posted, heard, say } = mounted();
    iframe.dispatchEvent(new Event("load"));
    iframe.dispatchEvent(new Event("load"));
    port.post({ t: "draw" });
    say({ t: "ready" });
    expect(posted).not.toHaveBeenCalled();
    expect(heard).not.toHaveBeenCalled();
    port.remove();
    expect(document.querySelector("iframe")).toBeNull();
  });
});
