import type { SourceView } from "@bindings/SourceView";
import { describe, expect, it } from "vitest";
import { ADD_KINDS, addKindsFor, firstAddKind } from "./sourceAdd";
import { visibleSources } from "./pluginSources";

const view = (id: string, kind: SourceView["kind"]): SourceView => ({ id, kind }) as SourceView;

describe("addKindsFor", () => {
  it("offers every kind with Remote marketplace on", () => {
    expect(addKindsFor(true)).toEqual(ADD_KINDS);
    expect(firstAddKind(true)).toBe("company-copy");
  });
  it("offers the local folder and the offline export with it off", () => {
    expect(addKindsFor(false)).toEqual(["offline-export", "local-folder"]);
    expect(firstAddKind(false)).toBe("local-folder");
  });
});

describe("visibleSources", () => {
  const all = [view("a", "papote-catalogue"), view("b", "local-folder"), view("c", "offline-export"), view("d", "local-folder")];
  it("keeps every source with Remote marketplace on", () => {
    expect(visibleSources(all, true).map((s) => s.id)).toEqual(["a", "b", "c", "d"]);
  });
  it("keeps local folders and offline exports with it off, in order", () => {
    expect(visibleSources(all, false).map((s) => s.id)).toEqual(["b", "c", "d"]);
  });
});
