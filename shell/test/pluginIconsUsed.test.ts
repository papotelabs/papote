// Every icon name the shipped plugins use is drawn by the shell at once (ui/lib/Icon.tsx's own
// drawings, with no wait for the whole library's chunk), not its placeholder square: the names in
// plugins/*/plugin.json and in their views (test/iconUses.ts says what it reads), and the terminal
// profiles' icons the Terminal crate and plugin assign.
//
// Not found here, as they are not literals in those files: a dashboard's or custom profile's
// icon the person chose (the picker offers ICON_CATALOGUE, the library's chunk drawing each:
// lucideLibrary.test.ts), names a backend
// sends at run time other than the profiles' (a card's or tool's answer), and a map read by a
// computed key whose map is not named with ICON.

import { describe, expect, it } from "vitest";
import { iconFor } from "../src/ui/lib/Icon";
import { LUCIDE_NAME, candidateIcons, pluginIconUses, sourceIcons } from "./iconUses";

const placeholder = iconFor("no-such-icon");

// The files as text (Vite inlines them; its options must be written out at each call).
const MANIFESTS = import.meta.glob<string>("../../plugins/*/plugin.json", { eager: true, query: "?raw", import: "default" });
// lucideNames.ts: the whole library's names (the catalogue), not names a plugin draws.
const SOURCES = import.meta.glob<string>(
  [
    "../../plugins/*/views/**/*.ts", "../../plugins/*/shared/**/*.ts", "../../packages/plugin/src/**/*.ts", "!**/node_modules/**", "!**/dist/**",
    "!../../packages/plugin/src/lucideNames.ts",
  ],
  { eager: true, query: "?raw", import: "default" },
);
// The shells the Terminal crate detects (PowerShell, cmd, Git Bash, WSL, developer shells, the
// `/etc/shells` ones), and the Terminal plugin's default for a custom profile.
const PROFILES = import.meta.glob<string>(
  ["../../crates/papote-terminal/src/profiles/*.rs", "!../../crates/papote-terminal/src/profiles/tests.rs"],
  { eager: true, query: "?raw", import: "default" },
);
const CUSTOM_PROFILES = import.meta.glob<string>("../../plugins/terminal/backend/src/custom.rs", { eager: true, query: "?raw", import: "default" });

/** The icons the shells' profiles get: each `Candidate::new`'s, and a custom profile's default. */
function profileIcons(): string[] {
  const detected = Object.values(PROFILES).flatMap(candidateIcons);
  const custom = Object.values(CUSTOM_PROFILES).flatMap((code) => [...code.matchAll(/const DEFAULT_ICON: &str = "([^"]+)"/g)].map((m) => m[1] ?? ""));
  return [...detected, ...custom];
}

describe("the icons the shipped plugins use", () => {
  const uses = pluginIconUses(MANIFESTS, SOURCES);

  it("finds the uses it should (the scan itself works)", () => {
    const names = new Set(uses.map((u) => u.name));
    // One of each form: a manifest icon, an `icon:` prop, a helper's argument, a constant.
    for (const name of ["git-merge", "file-check", "list", "file-pen", "folder-git-2", "undo", "layout-dashboard"]) {
      expect(names.has(name), name).toBe(true);
    }
    expect(uses.length).toBeGreaterThan(200);
  });

  it("are each drawn, not the placeholder", () => {
    const missing = uses
      .filter((u) => LUCIDE_NAME.test(u.name) && iconFor(u.name) === placeholder)
      .map((u) => `${u.name} (${u.file})`);
    expect([...new Set(missing)].sort()).toEqual([]);
  });

  it("are Lucide names, so none is skipped by the check above", () => {
    expect(uses.filter((u) => !LUCIDE_NAME.test(u.name)).map((u) => `${u.name} (${u.file})`)).toEqual([]);
  });
});

describe("the terminal profiles' icons", () => {
  const icons = profileIcons();

  it("are found in the Terminal crate and plugin", () => {
    // PowerShell (both), cmd, Git Bash, WSL, a Unix shell.
    expect(new Set(icons)).toEqual(new Set(["square-chevron-right", "square-terminal", "git-branch", "server", "terminal"]));
  });

  it.each(["square-chevron-right", "square-terminal", "git-branch", "server", "terminal"])("%s is drawn, not the placeholder", (name) => {
    expect(iconFor(name)).not.toBe(placeholder);
  });
});

describe("sourceIcons", () => {
  it("reads an icon prop, a ternary, setProp, a LiveProp, constants and an icon parameter", () => {
    const code = [
      "// icon: \"in-a-comment\"",
      "el(\"ui-button\", { tone: \"primary\", icon: busy ? \"x\" : \"rotate-cw\" }, [w.t(\"go\")]);",
      "const look = cond ? icon : \"not-an-icon\";",
      "setProp(chip, \"icon\", face.icon); setProp(chip, \"icon\", \"star\"); setProp(chip, \"label\", \"nope\");",
      "...kindIcon.set(p ? KIND_ICON[p.kind] : \"circle\")",
      "export const KIND_ICONS: Record<Kind, string> = { ui: \"layout-dashboard\", html: \"file-code\" };",
      "const LABELLED_ICONS = [\"server\", \"cloud\"] as const;",
      "export const WORKTREE_ICON = \"folder-git-2\";",
      "export const ICON_WORDS = { kanban: \"iconKanban\", \"square-check\": \"iconCheck\" };",
      "const BY_ICON = { \"file-json\": [\"json\", \"jsonc\"], image: [\"png\"] };",
      "function item(label: string, icon: string, run: () => void) { return el(\"ui-menu-item\", { label, icon }); }",
      "item(w.t(\"open\"), \"file-pen\", () => go());",
      "item(w.t(\"pull\"), mode === \"rebase\" ? \"git-branch\" : \"arrow-down\", () => go());",
      "const a = { icon: typeof x.icon === \"string\" ? x.icon : \"\" };",
      "type T = { word: Key; icon: string };",
    ].join("\n");
    expect(sourceIcons(code).sort()).toEqual(
      ["arrow-down", "circle", "cloud", "file-code", "file-json", "file-pen", "image", "folder-git-2", "git-branch", "kanban", "layout-dashboard", "rotate-cw", "server", "square-check", "star", "x"].sort(),
    );
  });
});
