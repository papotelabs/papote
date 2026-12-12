// @vitest-environment jsdom
// What a person approves reads as what is approved: a confirmation's title and details isolated
// from a bidi character and wrapped anywhere, its right-click menu opening on Copy text rather
// than on Confirm, an external link's tooltip naming the address it opens, and a setting value
// shown for Approve with its hidden characters written out.

import type { SettingIssue } from "@bindings/SettingIssue";
import type { SettingSchema } from "@bindings/SettingSchema";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { describe, expect, it } from "vitest";
import { escapeHidden } from "../src/state/escapeHidden";
import { externalTitle } from "../src/state/external";
import { CONFIRM_DETAILS, CONFIRM_TITLE } from "../src/ui/cards/look";
import confirmationSource from "../src/ui/cards/ConfirmationCard.tsx?raw";
import refusedSource from "../src/ui/cards/PermissionRefusedCard.tsx?raw";
import { SettingRow } from "../src/ui/settings/SettingRow";

describe("the confirmation card's text", () => {
  it("isolates the title and the details, and wraps a long path anywhere", () => {
    expect(CONFIRM_TITLE).toContain("[unicode-bidi:isolate]");
    expect(CONFIRM_TITLE).toContain("[overflow-wrap:anywhere]");
    expect(CONFIRM_DETAILS).toContain("[unicode-bidi:isolate]");
    expect(CONFIRM_DETAILS).toContain("[&_code]:[unicode-bidi:isolate]");
  });
});

describe("a card's right-click menu", () => {
  /** Where in a card's source its menu lists Copy text and its first answer. */
  const order = (source: string, answers: string): [number, number] => [source.indexOf("...cardCopyEntries("), source.indexOf(answers)];
  it("lists Copy text before the answers, so the focused first item never answers", () => {
    const [copy, confirm] = order(confirmationSource, "...confirmationEntries(");
    expect(copy).toBeGreaterThan(0);
    expect(copy).toBeLessThan(confirm);
    const [copyRefused, refused] = order(refusedSource, "...refusedEntries(");
    expect(copyRefused).toBeGreaterThan(0);
    expect(copyRefused).toBeLessThan(refused);
  });
});

describe("an external link's tooltip", () => {
  it("always holds the address it opens", () => {
    expect(externalTitle("https://evil.example", "https://papote.dev/docs")).toBe("https://papote.dev/docs · https://evil.example");
    expect(externalTitle("https://papote.dev", null)).toBe("https://papote.dev");
    expect(externalTitle("https://papote.dev", "  ")).toBe("https://papote.dev");
    expect(externalTitle("https://papote.dev", "https://papote.dev")).toBe("https://papote.dev");
  });
});

describe("a value shown for Approve", () => {
  it("writes controls, bidi and zero-width characters as \\u{XXXX}", () => {
    const ch = (code: number) => String.fromCodePoint(code);
    expect(escapeHidden(`run${ch(0x202e)}exe.txt`)).toBe("run\\u{202E}exe.txt");
    expect(escapeHidden(`a${ch(0x200b)}b${ch(0x2066)}c${ch(0x2069)}${ch(0xfeff)}`)).toBe("a\\u{200B}b\\u{2066}c\\u{2069}\\u{FEFF}");
    expect(escapeHidden("line\nnext\u0007")).toBe("line\\u{000A}next\\u{0007}");
    expect(escapeHidden("cargo build --release")).toBe("cargo build --release");
  });

  it("is how the setting row shows a value waiting for approval", () => {
    const host = document.createElement("div");
    const issue = { kind: "needsApproval", value: `run${String.fromCodePoint(0x202e)}exe.txt` } as unknown as SettingIssue;
    const dispose = render(() => createComponent(SettingRow, {
      setting: "command", schema: { type: "string", title: "Command" } as unknown as SettingSchema, draft: "", overridden: false, issue,
      error: undefined, disabled: false, file: ".papote/settings.json", browse: {} as never,
      onDraft: () => { /* none */ }, onReset: () => { /* none */ }, onApprove: () => { /* none */ },
    }), host);
    const line = host.querySelector("[data-issue]")?.textContent ?? "";
    dispose();
    expect(line).toContain("run\\u{202E}exe.txt");
    expect(line).not.toContain(String.fromCodePoint(0x202e));
  });
});
