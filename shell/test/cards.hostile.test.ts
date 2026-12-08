// The cards, when what they show is hostile: plugin-supplied words and links (a plugin card's
// fallback, a notification's link), outcomes of the wrong shape, ids that name Object's own
// properties, and text that is huge, bidirectional or full of control characters and markup.
// The card components draw from these pure readers (state/cardOutcomes, state/refused,
// state/agentCall, state/linkText, ui/cards/cardMenus), so the rules are tested here without a page.

import type { Card } from "@bindings/Card";
import type { CardOutcome } from "@bindings/CardOutcome";
import type { NotifyAction } from "@bindings/NotifyAction";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { cardViewOf } from "../src/plugins/slots";
import { confirmOutcomeOf, notifyPressed, notifyTarget, whyOf } from "../src/state/cardOutcomes";
import { MAX_LINK, MAX_LINKS_PER_TEXT, linkScheme, linksOf, splitLinks } from "../src/state/linkText";
import { agentCallState, firstLine, savedEnd } from "../src/state/agentCall";
import { choose, describeAnswers, toAnswer } from "../src/state/questionForm";
import { refusedOutcomeOf } from "../src/state/refused";
import { secretRefOf } from "../src/state/secretRules";
import { parsePick } from "../src/state/turnFailedStrings";
import { statusLinkRoute } from "../src/state/statusLink";
import { cardCopyEntries, cardFrameEntries, cardJson, fallbackCardEntries } from "../src/ui/cards/cardMenus";

const BIDI = "\u202E\u2066\u2069\u200F\u061C";
const CONTROLS = "\u0000\u0007\u001b[31m\u007f\u0085  ";
const MARKUP = ["<script>alert(1)</script>", '"><img src=x onerror=alert(1)>', "{{constructor.constructor('alert(1)')()}}", "${alert(1)}", "<!--", "]]>"];
const PROTO_KEYS = ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf"];

function card(over: Record<string, unknown> = {}): Card {
  return { id: "c1", owner: "evil", kind: "k", status: null, data: {}, outcome: null, fallback: "words", ...over } as unknown as Card;
}

/** A text's segments written back, to check that no character was lost. */
function rebuilt(text: string): string {
  return splitLinks(text).map((s) => (s.t === "text" ? s.value : "\u0000")).join("");
}

describe("plugin cards: which view draws them", () => {
  const snapshot = {
    plugins: { dice: { cards: [{ kind: "roll", view: "dist/roll.js" }, { kind: "__proto__", view: "dist/p.js" }] } },
  } as unknown as PluginsSnapshot;

  it("finds a card's view only for an own plugin id, whatever Object holds", () => {
    expect(cardViewOf(snapshot, "dice", "roll")).toBe("dist/roll.js");
    for (const owner of PROTO_KEYS) expect(cardViewOf(snapshot, owner, "roll")).toBeNull();
  });

  it("finds nothing for a kind the plugin did not declare, or no snapshot", () => {
    for (const kind of ["constructor", "toString", "", "ROLL", `roll${CONTROLS}`, BIDI, "x".repeat(100_000)]) {
      expect(cardViewOf(snapshot, "dice", kind)).toBeNull();
    }
    expect(cardViewOf(undefined, "dice", "roll")).toBeNull();
    expect(cardViewOf({ plugins: { dice: null } }, "dice", "roll")).toBeNull();
  });
});

describe("the fallback of a card: links in hostile text", () => {
  it("never makes a chip of a web, mail or core address the shell follows itself", () => {
    for (const link of ["http://evil.test", "https://evil.test", "mailto:a@b.c", "conversation:x", "show:#/files", "papote:/settings"]) {
      expect(linkScheme(link)).toBeNull();
      expect(splitLinks(`[[${link}]] [x](${link})`).every((s) => s.t === "text")).toBe(true);
    }
  });

  it("keeps a javascript:, vbscript:, data: or blob: link as text, never a chip", () => {
    for (const link of ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "data:text/html,<script>alert(1)</script>", "vbscript:x", "blob:https://x/1"]) {
      const text = `before [[${link}|label]] after`;
      expect(splitLinks(text)).toEqual([{ t: "text", value: text }]);
    }
  });

  it("holds a plugin-shaped hostile link inside one link token: a chip is asked of the core, never written as an address", () => {
    // It is plugin-scheme shaped, so the chip asks the core, which refuses a route outside the
    // owner's tabs (links.rs). What the shell keeps: the text around never swallows the link.
    const link = "file:///etc/passwd";
    const segments = splitLinks(`before [[${link}|label]] after`);
    expect(segments.flatMap((s) => (s.t === "link" ? [s.link] : []))).toEqual([link]);
    expect(segments.map((s) => (s.t === "text" ? s.value : "")).join("")).not.toContain(link);
  });

  it("leaves a link with a control character or over the limit as text", () => {
    for (const bad of [`dice:a${CONTROLS}`, `dice:${"x".repeat(MAX_LINK)}`]) {
      expect(splitLinks(`[[${bad}]]`).every((s) => s.t === "text")).toBe(true);
    }
    expect(splitLinks(`[[dice:${"x".repeat(MAX_LINK - 5)}]]`).some((s) => s.t === "link")).toBe(true);
  });

  it("reads at most MAX_LINKS_PER_TEXT links of a text with ten thousand, quickly, losing no character", () => {
    const text = Array.from({ length: 10_000 }, (_, i) => `[[dice:n${i}]]`).join(" ");
    const started = performance.now();
    const segments = splitLinks(text);
    expect(performance.now() - started).toBeLessThan(2000);
    expect(segments.filter((s) => s.t === "link")).toHaveLength(MAX_LINKS_PER_TEXT);
    const back = segments.map((s) => (s.t === "text" ? s.value : `[[${s.link}]]`)).join("");
    expect(back).toBe(text);
  });

  it("splits huge, nested and unbalanced text without backtracking", () => {
    const shapes = [
      "[[".repeat(50_000),
      "]]".repeat(50_000),
      "[a](".repeat(20_000),
      `[${"a".repeat(200_000)}](dice:x)`,
      `[[${"|".repeat(100_000)}`,
      `${"`".repeat(100_000)}[[dice:x]]`,
      `[[dice:x]]${BIDI}${CONTROLS}`.repeat(5_000),
      "a".repeat(2_000_000),
    ];
    for (const text of shapes) {
      const started = performance.now();
      expect(rebuilt(text).length).toBeGreaterThan(0);
      expect(performance.now() - started).toBeLessThan(3000);
    }
  });

  it("keeps markup and script-like words as text values, untouched", () => {
    for (const m of MARKUP) {
      const out = splitLinks(`${m} [[dice:ok]] ${m}`);
      const text = out.map((s) => (s.t === "text" ? s.value : "")).join("");
      expect(text).toBe(`${m}  ${m}`);
    }
    expect(linksOf(["[[dice:a]] [[dice:a]]", "[[dice:b]]"])).toEqual(["dice:a", "dice:b"]);
  });
});

describe("a notification's button", () => {
  const link = (l: string): NotifyAction => ({ label: "Open", link: l });

  it("opens only a path of the app: never a script, data or network address", () => {
    for (const bad of ["javascript:alert(1)", "data:text/html,x", "//evil.test/x", "\\\\evil.test", "https://evil.test", "/\\evil.test", "/a\nb", "/a\u0000b", "", "/", " /x", "x"]) {
      expect(statusLinkRoute(bad)).toBeNull();
      expect(notifyTarget(link(bad)).kind).toBe("unsupported");
    }
    expect(notifyTarget(link("/w/dev/files")).kind).toBe("route");
  });

  it("refuses an app action it does not know, whatever its name", () => {
    for (const app of ["constructor", "__proto__", "rm -rf", "", "DEV-RESTART", 7, null, {}]) {
      expect(notifyTarget({ label: "x", app } as unknown as NotifyAction).kind).toBe("unsupported");
    }
    expect(notifyTarget({ label: "x", app: "dev-restart" } as unknown as NotifyAction).kind).toBe("app");
  });

  it("keeps a huge or hostile label and command as given, never parsed", () => {
    const label = `${"é".repeat(100_000)}${BIDI}${CONTROLS}`;
    expect(notifyTarget({ label, command: "x.y" })).toEqual({ kind: "command", command: "x.y", label });
  });

  it("reads pressed only when it is the boolean true", () => {
    for (const pressed of ["true", 1, {}, [], null, undefined, "__proto__"]) {
      expect(notifyPressed({ pressed } as unknown as CardOutcome)).toBe(false);
    }
    expect(notifyPressed({ pressed: true })).toBe(true);
    expect(notifyPressed(null)).toBe(false);
  });
});

describe("outcomes of the wrong shape", () => {
  const bad: unknown[] = [null, [], {}, { decision: 1 }, { decision: "__proto__" }, { decision: ["confirmed"] }, { decision: "confirmed", alsoAdded: [] }, { choice: {} }];

  it("reads a confirmation outcome only for a known decision, and a reason only when it is a non-blank string", () => {
    for (const o of bad) expect(confirmOutcomeOf(o as CardOutcome | null)).toBeNull();
    for (const reason of [1, {}, [], "   ", null, undefined]) {
      expect(confirmOutcomeOf({ decision: "declined", reason } as unknown as CardOutcome)).toEqual({ decision: "declined", reason: null });
    }
    const long = `${"r".repeat(1_000_000)}${BIDI}`;
    expect(confirmOutcomeOf({ decision: "declined", reason: long } as unknown as CardOutcome)?.reason).toBe(long);
  });

  it("reads a refused outcome only for a known choice, and reload only for its two words", () => {
    for (const o of bad) expect(refusedOutcomeOf(o as CardOutcome | null)).toBeNull();
    for (const choice of PROTO_KEYS) expect(refusedOutcomeOf({ choice } as unknown as CardOutcome)).toBeNull();
    expect(refusedOutcomeOf({ choice: "allowed-always", reload: "__proto__" } as unknown as CardOutcome)).toEqual({ choice: "allowed-always" });
    expect(refusedOutcomeOf({ choice: "allowed-always", reload: "done" } as unknown as CardOutcome)).toEqual({ choice: "allowed-always", reload: "done" });
  });

  it("knows a confirmation's why only by an own key", () => {
    for (const v of [...PROTO_KEYS, 1, null, undefined, {}, [], "", "x".repeat(10_000)]) expect(whyOf(v)).toBeNull();
  });

  it("reads an agent-call's saved end only for its three words, else the turn's status, else running", () => {
    for (const o of bad) expect(savedEnd(o as Card["outcome"])).toBeNull();
    expect(savedEnd({ outcome: "constructor" } as unknown as Card["outcome"])).toBeNull();
    expect(agentCallState({ outcome: ["stopped"] } as unknown as Card["outcome"], undefined)).toBe("running");
    expect(agentCallState({ outcome: "stopped" } as unknown as Card["outcome"], undefined)).toBe("stopped");
  });

  it("takes the first line of a task of any size or shape", () => {
    expect(firstLine("")).toBe("");
    expect(firstLine("\n\r\n  \n")).toBe("");
    expect(firstLine(`\n\n  ${BIDI}head  \nrest`)).toBe(`${BIDI}head`);
    expect(firstLine(`${"x".repeat(2_000_000)}\nrest`)).toHaveLength(2_000_000);
    expect(firstLine(`${"\n".repeat(200_000)}last`)).toBe("last");
  });
});

describe("a question card's form under hostile answers", () => {
  const data = { questions: [{ header: "A", question: "?", multi: false, options: [] }] } as unknown as Parameters<typeof describeAnswers>[0];

  it("names a question by a hostile index without throwing", () => {
    for (const index of [-1, 99, 1.5, Number.NaN, Number.MAX_SAFE_INTEGER, 2 ** 40]) {
      const text = describeAnswers(data, [{ index, selected: ["x"], other: null, notes: null, dismissed: false }]);
      expect(typeof text).toBe("string");
    }
  });

  it("keeps labels named like Object's properties and a huge pick as plain strings", () => {
    let draft = { selected: [] as string[], otherOn: false, otherText: "", notes: "", dismissed: false };
    for (const label of [...PROTO_KEYS, "x".repeat(100_000)]) draft = choose(draft, label, true);
    expect(draft.selected).toHaveLength(PROTO_KEYS.length + 1);
    const answer = toAnswer([{ ...draft, otherOn: true, otherText: `  ${MARKUP[0]}  `, notes: `\n${BIDI}\n` }]);
    expect(answer).toMatchObject({ kind: "question", answers: [{ other: MARKUP[0], notes: BIDI }] });
    expect(Object.getPrototypeOf(answer)).toBe(Object.prototype);
  });
});

describe("the readers of references and picks", () => {
  it("reads a secret reference only as secret:<plugin>/<id>, without spaces or more slashes", () => {
    for (const ref of ["secret:a", "secret:a/b/c", "secret: a/b", "secret:a/ b", "secret:/b", "secret:a/", "SECRET:a/b", "secret:a/b\n", `secret:${"a".repeat(100_000)}/b\n`]) {
      expect(secretRefOf(ref)).toBeNull();
    }
    expect(secretRefOf("secret:__proto__/constructor")).toEqual({ plugin: "__proto__", id: "constructor" });
    const started = performance.now();
    secretRefOf(`secret:${"a".repeat(1_000_000)}`);
    expect(performance.now() - started).toBeLessThan(1000);
  });

  it("reads no model pick without its separator", () => {
    expect(parsePick("")).toBeNull();
    expect(parsePick("nosep")).toBeNull();
    expect(parsePick("__proto__")).toBeNull();
  });
});

describe("a card's right-click menus under hostile records", () => {
  it("offers Copy text only for a fallback with words, and copies it trimmed and whole", () => {
    const copied: string[] = [];
    const copy = (t: string) => { copied.push(t); };
    for (const fallback of ["", "   ", "\n\t "]) expect(cardCopyEntries(card({ fallback }), copy)).toEqual([]);
    const huge = `${BIDI}${"é".repeat(1_000_000)}${CONTROLS}`.trim();
    const entries = cardCopyEntries(card({ fallback: `  ${huge}  ` }), copy);
    expect(entries).toHaveLength(1);
    (entries[0] as { run: () => void }).run();
    expect(copied[0]).toBe(huge);
  });

  it("does not throw for a record that lacks its fallback", () => {
    for (const fallback of [undefined, null, 5, {}]) {
      expect(() => cardCopyEntries(card({ fallback }), () => undefined)).not.toThrow();
      expect(() => fallbackCardEntries(card({ fallback }), () => undefined)).not.toThrow();
      expect(() => cardFrameEntries(card({ fallback }), () => undefined)).not.toThrow();
    }
  });

  it("copies a record with __proto__ keys as JSON text, without polluting anything", () => {
    const data = JSON.parse('{"__proto__":{"polluted":true},"constructor":{"prototype":{"x":1}},"s":"<script>"}') as unknown;
    const json = cardJson(card({ data }));
    expect(json).toContain("<script>");
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    const parsed = JSON.parse(json) as { data: unknown };
    expect(parsed.data).toEqual(data);
  });

  it("copies a record of ten thousand fields", () => {
    const data = Object.fromEntries(Array.from({ length: 10_000 }, (_, i) => [`k${i}`, "v".repeat(50)]));
    expect(cardJson(card({ data })).length).toBeGreaterThan(500_000);
  });
});
