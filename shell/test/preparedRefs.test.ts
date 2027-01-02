// The `file` and `conversation` inputs' pure rules (state/preparedRefs.ts): a path checked as the
// core checks it and made relative to the workspace folder, the picker's choices by title most
// recent first, the input a `-32602` names, and the workspace's snapshot read for one workspace.

import type { Conversation } from "@bindings/Conversation";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { describe, expect, it } from "vitest";
import {
  MAX_CONVERSATION_CHOICES, chosenTitle, conversationChoices, fileFaultText, filePathFault, fileValueOf, inputFaultOf, workspaceReadOf,
} from "../src/state/preparedRefs";

const conv = (id: string, title: string, updatedAt: number): Conversation => ({ id, title, updatedAt, createdAt: 0 }) as unknown as Conversation;

describe("a file input's path", () => {
  it("is refused as the core refuses it, empty and relative ones taken", () => {
    expect(filePathFault("")).toBeNull();
    expect(filePathFault("docs/spec.md")).toBeNull();
    expect(filePathFault("docs\\spec.md")).toBeNull();
    expect(filePathFault("a..b/c")).toBeNull();
    expect(filePathFault("a\nb")).toBe("control");
    expect(filePathFault("\\\\srv\\share\\x")).toBe("unc");
    expect(filePathFault("//srv/x")).toBe("unc");
    expect(filePathFault("/etc/x")).toBe("absolute");
    expect(filePathFault("c:x")).toBe("drive");
    expect(filePathFault("a/../../b")).toBe("parent");
    expect(fileFaultText("outside")).toContain("outside the workspace folder");
  });

  it("is made relative to the folder when given whole inside it, and kept with its fault outside", () => {
    expect(fileValueOf("C:\\ws", "C:\\ws\\docs\\a.md")).toEqual({ value: "docs/a.md", fault: null });
    expect(fileValueOf("C:\\ws", "c:\\WS\\b.md")).toEqual({ value: "b.md", fault: null });
    expect(fileValueOf("/home/me/ws", "/home/me/ws/src/main.rs")).toEqual({ value: "src/main.rs", fault: null });
    expect(fileValueOf("C:\\ws", "D:\\other\\a.md")).toEqual({ value: "D:\\other\\a.md", fault: "outside" });
    // The folder itself is no file of it.
    expect(fileValueOf("C:\\ws", "C:\\ws")).toEqual({ value: "C:\\ws", fault: "outside" });
    expect(fileValueOf(null, "C:\\ws\\a.md")).toEqual({ value: "C:\\ws\\a.md", fault: "drive" });
    expect(fileValueOf(null, "  docs\\a.md ")).toEqual({ value: "docs/a.md", fault: null });
    expect(fileValueOf("C:\\ws", "../x")).toEqual({ value: "../x", fault: "parent" });
    expect(fileValueOf("C:\\ws", "   ")).toEqual({ value: "", fault: null });
  });
});

describe("a conversation input's choices", () => {
  const all: Record<string, Conversation | null> = {
    c_old: conv("c_old", "Fix the dock", 1),
    c_new: conv("c_new", "Review PAP-482", 3),
    c_mid: conv("c_mid", "", 2),
    c_gone: null,
  };
  const when = (ms: number) => `t${ms}`;

  it("lists every present one by title, most recent first, the id sent", () => {
    expect(conversationChoices(all, "", when)).toEqual([
      { value: "c_new", label: "Review PAP-482", detail: "t3", icon: undefined },
      { value: "c_mid", label: "Untitled conversation", detail: "t2", icon: undefined },
      { value: "c_old", label: "Fix the dock", detail: "t1", icon: undefined },
    ]);
  });

  it("narrows by the title typed, ignoring case, and lists at most a page", () => {
    expect(conversationChoices(all, "DOCK", when).map((c) => c.value)).toEqual(["c_old"]);
    expect(conversationChoices(all, "nothing", when)).toEqual([]);
    const many = Object.fromEntries(Array.from({ length: 80 }, (_, i) => [`c_${i}`, conv(`c_${i}`, `T${i}`, i)]));
    const listed = conversationChoices(many, "", when);
    expect(listed).toHaveLength(MAX_CONVERSATION_CHOICES);
    expect(listed[0]?.value).toBe("c_79");
  });

  it("shows a chosen one's title, or its id once it is gone", () => {
    expect(chosenTitle(all, "c_new")).toBe("Review PAP-482");
    expect(chosenTitle(all, "c_gone")).toBe("c_gone");
    expect(chosenTitle(undefined, "c_new")).toBe("c_new");
    expect(chosenTitle(all, "")).toBe("");
  });
});

describe("a refused value", () => {
  it("names its input, or none", () => {
    expect(inputFaultOf("input \"ref\": no conversation c_1 in this workspace")).toEqual({ name: "ref", message: "no conversation c_1 in this workspace" });
    expect(inputFaultOf("input \"doc\": \"/x\" is an absolute path:\ngive one")).toEqual({ name: "doc", message: "\"/x\" is an absolute path:\ngive one" });
    expect(inputFaultOf("the preset declares no input \"x\"")).toBeNull();
  });
});

describe("the workspace's snapshot", () => {
  const snapshot = (slug: string) => ({ workspace: { slug, folder: null }, conversations: {} }) as unknown as WorkspaceSnapshot;
  it("is read for the dialog's own workspace only", () => {
    expect(workspaceReadOf({ status: "loading", error: null, errorCode: null, data: undefined }, "dev")).toEqual({ kind: "loading" });
    expect(workspaceReadOf({ status: "ready", error: null, errorCode: null, data: snapshot("other") }, "dev")).toEqual({ kind: "loading" });
    expect(workspaceReadOf({ status: "ready", error: null, errorCode: null, data: snapshot("dev") }, "dev")).toMatchObject({ kind: "ready" });
    expect(workspaceReadOf({ status: "error", error: "gone", errorCode: -32001, data: snapshot("dev") }, "dev")).toEqual({ kind: "failed", message: "gone" });
    expect(workspaceReadOf({ status: "error", error: null, errorCode: null, data: undefined }, "dev")).toEqual({ kind: "failed", message: "" });
  });
});
