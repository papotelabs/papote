import { describe, expect, it } from "vitest";
import { strings } from "../views/strings.ts";

describe("strings", () => {
  it("fills named placeholders, numbers in the locale's format", () => {
    const s = strings("en");
    expect(s.t("listFailed", { path: "src", reason: "gone" })).toBe("Could not list src: gone");
    expect(s.plural("more", 1)).toBe("1 more entry not listed");
    expect(s.plural("more", 12000)).toBe("12,000 more entries not listed");
  });

  it("nests plurals: matches in files", () => {
    const s = strings("en");
    expect(s.plural("matches", 1, { files: s.plural("files", 1) })).toBe("1 match in 1 file");
    expect(s.plural("matches", 1200, { files: s.plural("files", 3) })).toBe("1,200 matches in 3 files");
    expect(strings("de").count(1200)).toBe("1.200");
  });

  it("formats sizes in the locale's units", () => {
    const s = strings("en");
    expect(s.size(512)).toBe("512 byte");
    expect(s.size(1536)).toBe("1.5 kB");
    expect(s.size(10 * 1024 * 1024)).toBe("10 MB");
    expect(s.megabytes(10)).toBe("10 MB");
    expect(strings("de").size(1536)).toBe("1,5 kB");
  });

  it("falls back to English words for another locale, and to en for an unknown tag", () => {
    expect(strings("fr").t("readOnly")).toBe("Read-only");
    expect(strings("not a locale!").locale).toBe("en");
  });

  it("sorts names the locale's way, digits as numbers", () => {
    const s = strings("en");
    expect(["file10", "File9", "a"].sort(s.compare)).toEqual(["a", "File9", "file10"]);
  });
});
