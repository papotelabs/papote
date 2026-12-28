// @vitest-environment jsdom
// The regexes rewritten to avoid backtracking (SonarQube S8786 / S5843): same matches as before,
// and a long adversarial input finishes at once.

import { describe, expect, it } from "vitest";
import { redact } from "../src/api/windowConsole";
import { endOutcome } from "../src/state/conversationEnd";
import { escapeHidden } from "../src/state/escapeHidden";
import { withoutTrailingDots } from "../src/state/trailingDots";
import { cleanLine } from "../src/terminal/clipboard";
import { wordAt } from "../src/ui/lib/spelling";

const LONG = 200_000;

function quick(run: () => void): void {
  const start = performance.now();
  run();
  expect(performance.now() - start).toBeLessThan(1000);
}

describe("withoutTrailingDots", () => {
  it("drops the full stops that end the text, and only those", () => {
    expect(withoutTrailingDots("failed...")).toBe("failed");
    expect(withoutTrailingDots("a.b.c.")).toBe("a.b.c");
    expect(withoutTrailingDots("a. b")).toBe("a. b");
    expect(withoutTrailingDots("...")).toBe("");
    expect(withoutTrailingDots("")).toBe("");
  });

  it("is linear on a long run of dots followed by another character", () => {
    const text = `${".".repeat(LONG)}x`;
    quick(() => { expect(withoutTrailingDots(text)).toBe(text); });
    quick(() => { expect(withoutTrailingDots(".".repeat(LONG))).toBe(""); });
  });
});

describe("cleanLine", () => {
  it("removes CSI and OSC sequences, controls but tab, and trailing blanks", () => {
    expect(cleanLine("\x1b[31mred\x1b[0m")).toBe("red");
    expect(cleanLine("\x1b]0;title\x07text")).toBe("text");
    expect(cleanLine(`\x1b]8;;http://x\x1b${String.fromCharCode(92)}link`)).toBe("link");
    expect(cleanLine("\x1bMup\x07\x7f")).toBe("up");
    expect(cleanLine("a\tb \t ")).toBe("a\tb");
    expect(cleanLine("a\u00a0b\u00a0")).toBe("a b");
    expect(cleanLine("\x1b")).toBe("");
  });

  it("is linear on long runs of blanks, parameters and unterminated sequences", () => {
    quick(() => { expect(cleanLine(`a${" ".repeat(LONG)}b`)).toBe(`a${" ".repeat(LONG)}b`); });
    quick(() => { expect(cleanLine(`a${" \t".repeat(LONG)}`)).toBe("a"); });
    quick(() => { cleanLine(`\x1b[${"0".repeat(LONG)}`); });
    quick(() => { cleanLine(`\x1b]${"x".repeat(LONG)}`); });
    quick(() => { cleanLine("\x1b[0".repeat(LONG)); });
  });
});

describe("redact", () => {
  it("hides the value of token=, password=, apikey=, api_key= and quoted JSON keys", () => {
    expect(redact("token=abc123")).toBe("token=[redacted]");
    expect(redact("Password = hunter2 next")).toContain("[redacted]");
    expect(redact("apikey=zzz")).toBe("apikey=[redacted]");
    expect(redact("API_KEY=zzz")).toBe("API_KEY=[redacted]");
    expect(redact('{"secret": "a b"}')).toBe('{"secret": [redacted]}');
    expect(redact("api key=zzz")).toBe("api key=zzz");
    expect(redact("nothing to hide")).toBe("nothing to hide");
  });

  it("is linear on a long run of blanks after a key name", () => {
    quick(() => redact(`token${" ".repeat(LONG)}x`));
    quick(() => redact("token ".repeat(LONG / 4)));
    quick(() => redact(`password=${'"'.repeat(LONG)}`));
  });
});

describe("endOutcome", () => {
  const url = "https://example.com/pull/1";
  const outcome = (message: string) => endOutcome({ message, link: { url, title: "PR" } });

  it("drops the link and the separators before it, and nothing else", () => {
    expect(outcome(`Opened: ${url}`)).toBe("Opened");
    expect(outcome(`Opened — ${url}`)).toBe("Opened");
    expect(outcome(`Opened -\t: ${url}`)).toBe("Opened");
    expect(outcome(`Opened ${url}`)).toBe("Opened");
    expect(outcome(url)).toBe("");
    expect(outcome("Opened: elsewhere")).toBe("Opened: elsewhere");
    expect(endOutcome({ message: " done ", link: undefined })).toBe("done");
  });

  it("is linear on a long run of separators that is not at the end", () => {
    const text = `${": ".repeat(LONG)}x ${url}`;
    quick(() => { expect(outcome(text)).toBe(`${": ".repeat(LONG)}x`); });
    quick(() => { expect(outcome(`${" ".repeat(LONG)}${url}`)).toBe(""); });
  });
});

describe("wordAt", () => {
  const at = (text: string) => wordAt(text, 1, 1)?.word ?? null;

  it("leaves out the quotes around the word, and finds its place", () => {
    expect(at("'quoted'")).toBe("quoted");
    expect(at("’’it’s’’")).toBe("it’s");
    expect(wordAt("say 'hi' now", 6, 6)).toEqual({ word: "hi", start: 5, end: 7 });
    expect(at("''")).toBeNull();
    expect(at("12")).toBeNull();
  });

  it("is linear on a long run of quotes", () => {
    const quotes = "'".repeat(LONG);
    quick(() => { expect(wordAt(`${quotes}a${quotes}`, 0, LONG * 2 + 1)?.word).toBe("a"); });
    quick(() => { expect(wordAt(`a${quotes}`, 0, LONG + 1)?.word).toBe("a"); });
    quick(() => { expect(wordAt(`${quotes}a`, 0, LONG + 1)?.word).toBe("a"); });
  });
});

describe("escapeHidden", () => {
  it("keeps visible text and spells a hidden character", () => {
    expect(escapeHidden("abc é")).toBe("abc é");
    const backslash = String.fromCharCode(92);
    expect(escapeHidden(`a${String.fromCodePoint(0x200b)}b`)).toBe(`a${backslash}u{200B}b`);
  });
});
