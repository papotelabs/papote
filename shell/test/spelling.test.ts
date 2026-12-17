// @vitest-environment jsdom
// The spelling suggestions of a text field's right-click menu (ui/lib/spelling.ts): the word under
// the caret, the fields that check spelling, the app's answer read defensively, and the word
// replaced (or added to the dictionary) once the menu closed.

import { describe, expect, it } from "vitest";
import { SEPARATOR, type MenuAction } from "../src/ui/lib/contextMenu";
import { createSpelling, spellCheckOf, spellingField, wordAt } from "../src/ui/lib/spelling";

describe("wordAt", () => {
  it("takes the word around the caret, its quotes left out", () => {
    const text = "when theire is 'typo' here";
    expect(wordAt(text, 7, 7)).toEqual({ word: "theire", start: 5, end: 11 });
    expect(wordAt(text, 5, 5)).toEqual({ word: "theire", start: 5, end: 11 });
    expect(wordAt(text, 11, 11)).toEqual({ word: "theire", start: 5, end: 11 });
    expect(wordAt(text, 17, 17)).toEqual({ word: "typo", start: 16, end: 20 });
    expect(wordAt("l'été arrive", 2, 2)).toEqual({ word: "l'été", start: 0, end: 5 });
  });

  it("takes a selection that is one word, and nothing else", () => {
    expect(wordAt("when theire is", 5, 11)?.word).toBe("theire");
    expect(wordAt("when theire is", 0, 11)).toBeNull();
    expect(wordAt("a  b", 2, 2)).toBeNull();
    expect(wordAt("1234", 2, 2)).toBeNull();
    expect(wordAt("", 0, 0)).toBeNull();
  });
});

describe("spellingField", () => {
  it("is a text field or text area that checks spelling and can be edited", () => {
    document.body.innerHTML = `
      <textarea id="a"></textarea><input id="b"><input id="c" type="password">
      <textarea id="d" spellcheck="false"></textarea><div spellcheck="false"><input id="e"></div>
      <textarea id="f" readonly></textarea><span id="g"></span>`;
    const at = (id: string) => document.getElementById(id);
    expect(spellingField(at("a"))).toBe(at("a"));
    expect(spellingField(at("b"))).toBe(at("b"));
    for (const id of ["c", "d", "e", "f", "g"]) expect(spellingField(at(id)), id).toBeNull();
  });
});

it("spellCheckOf reads the answer defensively", () => {
  expect(spellCheckOf({ misspelled: true, suggestions: ["their", 3, " ", "there"] })).toEqual({ misspelled: true, suggestions: ["their", "there"] });
  expect(spellCheckOf(null)).toEqual({ misspelled: false, suggestions: [] });
  expect(spellCheckOf({ misspelled: "yes" }).misspelled).toBe(false);
});

describe("createSpelling", () => {
  const field = (text: string, caret: number) => {
    document.body.innerHTML = `<textarea id="t"></textarea>`;
    const t = document.getElementById("t") as HTMLTextAreaElement;
    t.value = text;
    t.setSelectionRange(caret, caret);
    return t;
  };
  const app = (answer: unknown) => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const invoke = <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return Promise.resolve((command === "spell_check" ? answer : null) as T);
    };
    return { calls, invoke };
  };
  // The menu's "after it closed" runs at once; the answer's deadline never comes.
  const now = (f: () => void, ms: number) => { if (ms === 0) f(); };
  const pick = (entries: readonly unknown[], id: string) => {
    const e = entries.find((x): x is MenuAction => x !== SEPARATOR && (x as MenuAction).id === id);
    e?.run();
  };

  it("offers the suggestions first and replaces the word once the menu closed", async () => {
    const t = field("when theire is", 7);
    const inputs: string[] = [];
    t.addEventListener("input", () => { inputs.push(t.value); });
    const a = app({ misspelled: true, suggestions: ["their", "there"] });
    const spelling = createSpelling({ invoke: a.invoke, setTimer: now });
    const found = await spelling.lookup(t);
    expect(a.calls).toEqual([{ command: "spell_check", args: { word: "theire" } }]);
    expect(found?.entries.map((e) => (e === SEPARATOR ? "|" : e.label))).toEqual(["their", "there", "|", "Add to dictionary"]);
    pick(found?.entries ?? [], "spelling.1");
    found?.done();
    found?.done();
    expect(t.value).toBe("when there is");
    expect(inputs).toEqual(["when there is"]);
  });

  it("adds the word to the dictionary, and says when there is no suggestion", async () => {
    const t = field("zxqv", 1);
    const a = app({ misspelled: true, suggestions: [] });
    const found = await createSpelling({ invoke: a.invoke, setTimer: now }).lookup(t);
    expect(found?.entries[0]).toMatchObject({ label: "No suggestions", disabled: true });
    pick(found?.entries ?? [], "spelling.add");
    found?.done();
    expect(a.calls.at(-1)).toEqual({ command: "spell_add", args: { word: "zxqv" } });
    expect(t.value).toBe("zxqv");
  });

  it("adds nothing for a word spelled right, a field changed meanwhile or no answer in time", async () => {
    expect(await createSpelling({ invoke: app({ misspelled: false, suggestions: [] }).invoke, setTimer: now }).lookup(field("their", 2))).toBeNull();

    const t = field("theire", 2);
    const found = await createSpelling({ invoke: app({ misspelled: true, suggestions: ["their"] }).invoke, setTimer: now }).lookup(t);
    t.value = "something else";
    pick(found?.entries ?? [], "spelling.0");
    found?.done();
    expect(t.value).toBe("something else");

    const never = <T,>() => new Promise<T>(() => undefined);
    expect(await createSpelling({ invoke: never, wait: 5 }).lookup(field("theire", 2))).toBeNull();
  });
});
