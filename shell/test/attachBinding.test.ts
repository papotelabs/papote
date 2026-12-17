// state/attach.ts: the draft stores bound to the one connection, the words of a refused upload, and
// when files may be attached. The connection is a fake that records each request.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const fake = vi.hoisted(() => ({ request: vi.fn() }));

vi.mock("../src/state/client", () => ({
  connection: { request: fake.request },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("../src/state/choices", () => ({ choices: { options: null } }));
vi.mock("../src/state/imageCodec", () => ({ browserCodec: { decode: () => Promise.reject(new Error("no codec")) } }));

const { choices } = await import("../src/state/choices");
const { addErrorText, admitFiles, admitImages, draftFiles, draftImages, attachmentCache } = await import("../src/state/attach");

beforeEach(() => { fake.request.mockReset(); });

const failure = (code: number, message: string, data?: unknown) => new RpcFailure({ code, message, data });

describe("addErrorText", () => {
  it("capitalises what an invalid request says, without its `invalid:` prefix", () => {
    expect(addErrorText(failure(codes.invalidParams, "invalid: file name is empty"))).toBe("File name is empty");
  });

  it("says an ended conversation has ended", () => {
    expect(addErrorText(failure(codes.conflict, "conflict", { reason: "ended" }))).toBe("This conversation has ended.");
  });

  it("gives another conflict's own message", () => {
    expect(addErrorText(failure(codes.conflict, "something else changed"))).toBe("something else changed");
  });

  it("says a missing conversation is no longer found", () => {
    expect(addErrorText(failure(codes.notFound, "nope"))).toBe("This conversation is no longer found.");
  });

  it("gives an RPC failure of another code, and any other error, as its message", () => {
    expect(addErrorText(failure(-32603, "boom"))).toBe("boom");
    expect(addErrorText(new Error("socket lost"))).toBe("socket lost");
    expect(addErrorText("plain")).toBe("plain");
  });
});

describe("admitFiles", () => {
  it("takes files in a workspace", () => {
    expect(admitFiles("dev")).toEqual({ ok: true });
  });

  it("refuses files outside any workspace, with the words that say why", () => {
    const admit = admitFiles(null);
    expect(admit.ok).toBe(false);
    if (!admit.ok) expect(admit.reason).toMatch(/only in a workspace/);
  });
});

describe("admitImages", () => {
  it("takes images while the model's options are not known", () => {
    expect(admitImages({ provider: "demo", model: "default" })).toEqual({ ok: true });
  });

  it("takes images for a model that reads them, and refuses them, naming the provider, for one that does not", () => {
    const options = {
      providers: [{ id: "demo", label: "Demo", models: [{ id: "sees", label: "Sees", takesImages: true }, { id: "blind", label: "Blind", takesImages: false }] }],
    };
    choices.options = options as unknown as typeof choices.options;
    try {
      expect(admitImages({ provider: "demo", model: "sees" })).toEqual({ ok: true });
      const refused = admitImages({ provider: "demo", model: "blind" });
      expect(refused.ok).toBe(false);
      if (!refused.ok) expect(refused.reason).toContain("Demo");
    } finally {
      choices.options = null;
    }
  });
});

describe("the bound draft stores", () => {
  it("send a file's announcement and parts as attachment.addFile and attachment.addFilePart", async () => {
    fake.request.mockImplementation((method: string) => {
      if (method === "attachment.addFile") return Promise.resolve({ attachment: { id: "a_1", name: "n.txt", path: "n.txt" } });
      if (method === "attachment.addFilePart") return Promise.resolve({ received: 2, complete: true });
      return Promise.resolve(null);
    });
    await draftFiles.attach("c_bound", [new File(["hi"], "n.txt")], { ok: true });
    expect(fake.request).toHaveBeenCalledWith("attachment.addFile", { conversation: "c_bound", name: "n.txt", size: 2 });
    expect(fake.request).toHaveBeenCalledWith("attachment.addFilePart", { attachment: "a_1", offset: 0, data: "aGk=" });
    expect(draftFiles.ready("c_bound").map((f) => f.name)).toEqual(["n.txt"]);
    draftFiles.remove("c_bound", draftFiles.filesOf("c_bound")[0]?.key ?? "");
    expect(fake.request).toHaveBeenCalledWith("attachment.remove", { attachment: "a_1" });
  });

  it("show a refused announcement on the chip in words", async () => {
    fake.request.mockRejectedValue(failure(codes.notFound, "gone"));
    await draftFiles.attach("c_gone", [new File(["x"], "x.txt")], { ok: true });
    expect(draftFiles.filesOf("c_gone")[0]).toMatchObject({ state: "failed", error: "This conversation is no longer found." });
  });

  it("hold no image for a conversation that has none", () => {
    expect(draftImages.imagesOf("c_none")).toEqual([]);
  });

  it("ask the connection for a sent image through the cache, as attachment.get", async () => {
    fake.request.mockResolvedValue({ data: "aGk=", mime: "image/png" });
    const entry = await attachmentCache.get("c_img", "a_img");
    expect(fake.request).toHaveBeenCalledWith("attachment.get", { conversation: "c_img", attachment: "a_img" });
    expect(entry).toEqual({ kind: "ready", src: "data:image/png;base64,aGk=" });
  });
});
