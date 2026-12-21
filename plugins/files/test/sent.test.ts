// A text a reply was sent, in the Files tab's address and titles (views/sent.ts, address.ts): what
// the query names, the key no path can be, the address that shows it again, and its words.

import { describe, expect, it } from "vitest";
import { hasHint, placeOf, readAddress } from "../views/address.ts";
import { docId } from "../views/root.ts";
import { fingerprintOf, isAbsent, isSent, noteSent, readSent, sentDoc, sentEditorProps, sentKey, sentQuery, sentTitle } from "../views/sent.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");
const FP = "0123456789abcdef0123456789abcdef01234567";
const AT = Date.UTC(2026, 11, 20, 12);
const DAY = new Intl.DateTimeFormat("en", { dateStyle: "medium" }).format(AT);

describe("the query of a text sent", () => {
  it("names the fingerprint, the file and when the reply was made", () => {
    expect(readSent({ sent: FP, name: "rules.md", at: String(AT) })).toEqual({ fingerprint: FP, name: "rules.md", at: AT });
    expect(readSent({ sent: FP })).toEqual({ fingerprint: FP, name: null, at: null });
  });

  it("is none without a fingerprint of Papote's shape", () => {
    for (const sent of [undefined, "", "abc", FP.toUpperCase(), `${FP}0`, `../${FP.slice(3)}`, 7, [FP]]) {
      expect(readSent({ sent, name: "rules.md" })).toBeNull();
    }
  });

  it("keeps a name on one line and of a bounded length, and drops a time that is no number", () => {
    expect(readSent({ sent: FP, name: "  a\n b\t.md  " })?.name).toBe("a b .md");
    expect(readSent({ sent: FP, name: "x".repeat(500) })?.name).toHaveLength(200);
    expect(readSent({ sent: FP, name: "   " })?.name).toBeNull();
    expect(readSent({ sent: FP, name: 7 })?.name).toBeNull();
    for (const at of ["", "soon", "-5", "1.5", "1e9", "9".repeat(16), 7]) expect(readSent({ sent: FP, at })?.at).toBeNull();
  });
});

describe("the key of a text sent", () => {
  it("is no path of the workspace, and gives its fingerprint back", () => {
    const key = sentKey(FP);
    expect([isSent(key), fingerprintOf(key), key.startsWith("/")]).toEqual([true, FP, true]);
    for (const path of ["sent/a.md", "README.md", `sent/${FP}.md`, ""]) expect(isSent(path)).toBe(false);
  });

  it("opens in the editor from the backend's `sent` source, read-only, as Markdown", () => {
    expect(sentEditorProps(sentKey(FP))).toEqual({ doc: `/sent/${FP}.md`, path: FP, source: "sent", language: "markdown", readOnly: true });
  });

  it("names a document no file's can be, in the workspace folder or a worktree, whatever the file's name", () => {
    const { doc } = sentEditorProps(sentKey(FP));
    // A file may be named as the id once was (`sent:<fingerprint>`), or sit in a folder `sent`.
    const paths = [`sent:${FP}`, `sent/${FP}.md`, `${FP}.md`, FP, doc.slice(1)];
    for (const path of paths) {
      expect(readAddress({ tab: "files", path: path.split("/"), query: {} }).path).toBe(path);
      for (const root of [null, "fix-1"]) expect(docId(path, root)).not.toBe(doc);
    }
    // A path the address names never starts with `/`, and neither does a worktree's document.
    expect([doc.startsWith("/"), readAddress({ tab: "files", path: ["", "sent", `${FP}.md`], query: {} }).path, docId("a", "fix-1")]).toEqual([true, `sent/${FP}.md`, "wt:fix-1:a"]);
  });
});

describe("the address of a text sent", () => {
  it("is read only when no file is named, and is no hint to drop", () => {
    const a = readAddress({ tab: "files", path: [], query: { sent: FP, name: "rules.md" } });
    expect(a).toEqual({ path: "", sent: { fingerprint: FP, name: "rules.md", at: null } });
    expect(hasHint(a)).toBe(false);
    expect(readAddress({ tab: "files", path: ["src", "main.rs"], query: { sent: FP } })).toEqual({ path: "src/main.rs" });
    expect(readAddress({ tab: "files", path: [], query: { sent: "nope" } })).toEqual({ path: "" });
  });

  it("is written back from the key, with what the address said of it", () => {
    const key = noteSent({ fingerprint: FP, name: ".papote/instructions.md", at: AT });
    expect(placeOf(key)).toEqual({ path: [], query: { sent: FP, name: ".papote/instructions.md", at: String(AT) } });
    expect(readSent(sentQuery(key))).toEqual(sentDoc(key));
    // A key the address never named: its fingerprint alone.
    const other = sentKey("f".repeat(40));
    expect(placeOf(other)).toEqual({ path: [], query: { sent: "f".repeat(40) } });
    expect(placeOf("src/main.rs")).toEqual({ path: ["src", "main.rs"], query: {} });
    expect(placeOf(null)).toEqual({ path: [], query: {} });
  });
});

describe("the title of a text sent", () => {
  it("names the file and the day it was sent, a tab without the file's folder", () => {
    const key = noteSent({ fingerprint: FP, name: ".papote/instructions.md", at: AT });
    expect(sentTitle(key, s)).toBe(`.papote/instructions.md · sent ${DAY}`);
    expect(sentTitle(key, s, true)).toBe(`instructions.md · sent ${DAY}`);
    noteSent({ fingerprint: FP, name: "rules.md", at: null });
    expect(sentTitle(key, s)).toBe("rules.md · sent");
  });

  it("names the whole instruction set when no file is given", () => {
    const key = noteSent({ fingerprint: FP, name: null, at: null });
    expect(sentTitle(key, s)).toBe("Whole instructions sent");
    noteSent({ fingerprint: FP, name: null, at: AT });
    expect(sentTitle(key, s, true)).toBe(`Whole instructions sent ${DAY}`);
  });

  it("writes the day as the locale does", () => {
    const key = noteSent({ fingerprint: FP, name: "rules.md", at: AT });
    const fr = new Intl.DateTimeFormat("fr", { dateStyle: "medium" }).format(AT);
    expect(sentTitle(key, strings("fr"), true)).toBe(`rules.md · sent ${fr}`);
  });
});

describe("why a text sent is not shown", () => {
  it("is told apart from a file's facts", () => {
    expect([isAbsent({ absent: "not-stored" }), isAbsent({ absent: "unknown" })]).toEqual([true, true]);
    expect([isAbsent({ absent: "other" }), isAbsent(null), isAbsent({ path: "a", size: 1 })]).toEqual([false, false, false]);
  });
});
