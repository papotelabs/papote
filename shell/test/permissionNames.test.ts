// The buttons of a plugin's permission lists (ui/settings/PermissionLists.tsx) are named with their
// visible words first, as WCAG's "label in name" asks: a voice-control user says what they see
// (QA: axe `label-content-name-mismatch` on **Grant again**, named "Grant program:rg again").

import { describe, expect, it } from "vitest";
import { ps } from "../src/ui/settings/permissionStrings";

describe("a permission list's button", () => {
  it.each(["unblock", "block", "grantAgain", "remove"] as const)("is named with its visible words first (%s)", (key) => {
    const shown = ps(`lists.${key}`);
    expect(ps(`lists.${key}Label`, { item: "program:rg" }).startsWith(shown)).toBe(true);
  });
});
