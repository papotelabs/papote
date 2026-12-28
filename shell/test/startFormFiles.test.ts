// @vitest-environment jsdom
// The New conversation form's files (ui/dock/StartForm.tsx, stagedFiles.ts): a drop or Attach holds
// files in the page, a refusal is said, and Start uploads them into the conversation it created and
// sends them with the first message; files outside a workspace are refused.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Upload = { upload: (conversation: string) => Promise<unknown[]>; sent: (conversation: string) => void };
const fakes = vi.hoisted(() => ({
  start: vi.fn<(workspace: string | null, text: string, choice: unknown, attachments: unknown, ownFolder: unknown) => Promise<string>>(),
  pick: vi.fn<(options: { accept: string; multiple: boolean }) => Promise<File[]>>(),
  navigate: vi.fn(),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  startConversation: fakes.start,
  useWorkspace: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/startChoice", () => ({
  createStartChoice: () => ({ value: () => null, patch: () => ({}), choose: () => undefined }),
  createOwnFolderChoice: () => ({ value: () => undefined }),
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: fakes.navigate,
}));
vi.mock("../src/ui/lib/pickFiles", () => ({ pickFiles: fakes.pick }));
vi.mock("../src/ui/dock/AgentChip", () => ({ AgentChip: () => null }));
vi.mock("../src/ui/dock/OwnFolderSwitch", () => ({ OwnFolderSwitch: () => null }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => null }));

const { StartForm } = await import("../src/ui/dock/StartForm");
const { draftFiles, draftImages } = await import("../src/state/attach");

let dispose: (() => void) | undefined;
beforeEach(() => {
  fakes.start.mockReset();
  fakes.pick.mockReset();
  fakes.navigate.mockReset();
  vi.spyOn(draftImages, "attach").mockResolvedValue(undefined);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  draftFiles.drop("c_new");
  vi.restoreAllMocks();
});

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

const onStarted = vi.fn();
function mount(frame: string | null): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartForm, { frame, onCancel: () => undefined, onStarted }), host);
  return host;
}

const dropOn = (host: HTMLElement, files: File[]) => {
  const e = new Event("drop", { bubbles: true, cancelable: true }) as unknown as DragEvent;
  Object.defineProperty(e, "dataTransfer", { value: { types: ["Files"], files } });
  host.querySelector("form")?.dispatchEvent(e);
};
const start = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLButtonElement>("button")).find((b) => b.textContent === "Start ↵");
const chips = (host: HTMLElement) => Array.from(host.querySelectorAll<HTMLElement>("[data-draft-file]")).map((c) => c.textContent);

describe("the New conversation form's files", () => {
  it("holds a dropped file as a chip, which alone lets Start through", async () => {
    const host = mount("w");
    expect(start(host)?.disabled).toBe(true);
    dropOn(host, [new File(["hello"], "note.txt", { type: "text/plain" })]);
    await flush();
    expect(chips(host)[0]).toContain("note.txt");
    expect(start(host)?.disabled).toBe(false);
  });

  it("takes the files of the paperclip", async () => {
    const host = mount("w");
    fakes.pick.mockResolvedValue([new File(["a"], "a.txt")]);
    host.querySelector<HTMLElement>('[data-action="attach"]')?.click();
    await flush();
    expect(fakes.pick).toHaveBeenCalledWith({ accept: "", multiple: true });
    expect(chips(host)).toHaveLength(1);
  });

  it("removes a chip with its ✕, and Start waits again", async () => {
    const host = mount("w");
    dropOn(host, [new File(["a"], "a.txt")]);
    await flush();
    host.querySelector<HTMLElement>("[data-action=remove-file]")?.click();
    await flush();
    expect(chips(host)).toEqual([]);
    expect(start(host)?.disabled).toBe(true);
  });

  it("refuses files outside any workspace, saying why, and keeps no chip", async () => {
    const host = mount(null);
    dropOn(host, [new File(["a"], "a.txt")]);
    await flush();
    expect(chips(host)).toEqual([]);
    expect(host.querySelector("[data-file-notice]")?.textContent).toMatch(/only in a workspace/);
  });

  it("uploads the files into the conversation Start created and sends them with the first message", async () => {
    vi.spyOn(draftFiles, "attach").mockImplementation((conversation) => {
      draftFiles.restore(conversation, [{ attachment: "a_up", name: "note.txt", path: "note.txt", size: 5 }]);
      return Promise.resolve();
    });
    let carried: unknown[] = [];
    fakes.start.mockImplementation(async (_w, _text, _choice, attachments) => {
      const first = attachments as Upload;
      carried = await first.upload("c_new");
      first.sent("c_new");
      return "c_new";
    });
    const host = mount("w");
    dropOn(host, [new File(["hello"], "note.txt")]);
    await flush();
    start(host)?.click();
    await flush();
    expect(fakes.start).toHaveBeenCalledOnce();
    expect(fakes.start.mock.calls[0]?.[0]).toBe("w");
    expect(draftFiles.attach).toHaveBeenCalledWith("c_new", [expect.any(File)], { ok: true });
    expect(carried).toEqual(["a_up"]);
    // The files it took left the new conversation's draft.
    expect(draftFiles.filesOf("c_new")).toEqual([]);
    expect(onStarted).toHaveBeenCalled();
  });

  it("says why Start failed and keeps the chips", async () => {
    fakes.start.mockRejectedValue(new Error("no space left"));
    const host = mount("w");
    dropOn(host, [new File(["hello"], "note.txt")]);
    await flush();
    start(host)?.click();
    await flush();
    expect(host.textContent).toContain("no space left");
    expect(chips(host)).toHaveLength(1);
  });
});
