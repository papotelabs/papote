// @vitest-environment jsdom
// The composer's file attachments (Composer.tsx): a drop, a paste or Attach sorts what came into
// images and files; a draft's file chips show, Send takes the ready files with it and waits while
// attachments are being sorted; a refusal of files is said under the box.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  send: vi.fn<(conversation: string, text: string, attachments: unknown[]) => Promise<void>>(),
  pick: vi.fn<(options: { accept: string; multiple: boolean }) => Promise<File[]>>(),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  sendMessage: fakes.send,
}));
vi.mock("../src/ui/lib/pickFiles", () => ({ pickFiles: fakes.pick }));

const { Composer } = await import("../src/ui/dock/Composer");
const { draftFiles, draftImages } = await import("../src/state/attach");
const { setDraft } = await import("../src/state/drafts");

const conversation = (over: Record<string, unknown> = {}) => ({
  id: "c1", workspace: "w", title: "T", tags: [], state: "your-turn", agent: "papote.assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
  ...over,
}) as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeEach(() => {
  fakes.send.mockReset();
  fakes.pick.mockReset();
  vi.spyOn(draftFiles, "attach").mockResolvedValue(undefined);
  vi.spyOn(draftImages, "attach").mockResolvedValue(undefined);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setDraft("c1", "");
  draftFiles.drop("c1");
  vi.restoreAllMocks();
});

const flush = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(c: Conversation): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Composer, { conversation: c }), host);
  return host;
}

const dragEvent = (type: string, files: File[]) => {
  const e = new Event(type, { bubbles: true, cancelable: true }) as unknown as DragEvent;
  Object.defineProperty(e, "dataTransfer", { value: { types: ["Files"], files } });
  return e;
};
const send = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="send"]');

describe("attaching to the composer", () => {
  it("sends a dropped file to the file draft, and no image to the image draft, with files admitted in a workspace", async () => {
    const host = mount(conversation());
    const note = new File(["hello"], "note.txt", { type: "text/plain" });
    host.querySelector("form")?.dispatchEvent(dragEvent("drop", [note]));
    await flush();
    expect(draftFiles.attach).toHaveBeenCalledWith("c1", [note], { ok: true });
    expect(draftImages.attach).toHaveBeenCalledWith("c1", [], "drop", expect.anything());
  });

  it("refuses files outside a workspace, with the words that say why", async () => {
    const host = mount(conversation({ workspace: null }));
    const note = new File(["hello"], "note.txt");
    host.querySelector("form")?.dispatchEvent(dragEvent("drop", [note]));
    await flush();
    expect(draftFiles.attach).toHaveBeenCalledWith("c1", [note], expect.objectContaining({ ok: false }));
  });

  it("takes the files of the paperclip, as a pick", async () => {
    const host = mount(conversation());
    const a = new File(["a"], "a.txt");
    fakes.pick.mockResolvedValue([a]);
    host.querySelector<HTMLElement>('[data-action="attach"]')?.click();
    await flush();
    expect(fakes.pick).toHaveBeenCalledWith({ accept: "", multiple: true });
    expect(draftFiles.attach).toHaveBeenCalledWith("c1", [a], { ok: true });
    expect(draftImages.attach).toHaveBeenCalledWith("c1", [], "pick", expect.anything());
  });

  it("takes nothing from an empty pick", async () => {
    const host = mount(conversation());
    fakes.pick.mockResolvedValue([]);
    host.querySelector<HTMLElement>('[data-action="attach"]')?.click();
    await flush();
    expect(draftFiles.attach).not.toHaveBeenCalled();
  });

  it("holds Send, with its reason, while the first bytes of an attachment are being read", async () => {
    const host = mount(conversation());
    setDraft("c1", "hello");
    await flush();
    expect(send(host)?.disabled).toBe(false);
    host.querySelector("form")?.dispatchEvent(dragEvent("drop", [new File(["x"], "x.txt")]));
    expect(send(host)?.disabled).toBe(true);
    expect(send(host)?.title).toBe("Wait until the attachments are uploaded");
    await flush();
    expect(send(host)?.disabled).toBe(false);
  });

  it("shows a file draft's chips and the refusal of files under the box", () => {
    draftFiles.restore("c1", [{ attachment: "a_1", name: "report.pdf", path: "docs/report.pdf", size: 10 }]);
    draftFiles.setNotice("c1", "A message takes at most 20 files");
    const host = mount(conversation());
    expect(host.querySelector("[data-draft-file]")?.textContent).toContain("report.pdf");
    expect(host.querySelector("[data-file-notice]")?.textContent).toBe("A message takes at most 20 files");
  });

  it("removes a file from the draft with its ✕", async () => {
    draftFiles.restore("c1", [{ attachment: "a_1", name: "report.pdf", path: "docs/report.pdf", size: 10 }]);
    const host = mount(conversation());
    host.querySelector<HTMLElement>("[data-action=remove-file]")?.click();
    await flush();
    expect(host.querySelector("[data-draft-file]")).toBeNull();
  });
});

describe("sending the composer's files", () => {
  it("lets a ready file alone make a message, sent with its attachment, then empties the draft", async () => {
    draftFiles.restore("c1", [{ attachment: "a_1", name: "report.pdf", path: "docs/report.pdf", size: 10 }]);
    fakes.send.mockResolvedValue(undefined);
    const host = mount(conversation());
    expect(send(host)?.disabled).toBe(false);
    send(host)?.click();
    await flush();
    expect(fakes.send).toHaveBeenCalledWith("c1", "", ["a_1"]);
    expect(host.querySelector("[data-draft-file]")).toBeNull();
    expect(send(host)?.disabled).toBe(true);
  });

  it("keeps the files when the send fails, and says why", async () => {
    draftFiles.restore("c1", [{ attachment: "a_1", name: "report.pdf", path: "docs/report.pdf", size: 10 }]);
    fakes.send.mockRejectedValue(new Error("server down"));
    const host = mount(conversation());
    send(host)?.click();
    await flush();
    expect(host.textContent).toContain("server down");
    expect(host.querySelector("[data-draft-file]")).not.toBeNull();
  });
});
