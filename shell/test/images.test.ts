import { describe, expect, it } from "vitest";
import { LIMITS, WORDS, boxWithin, cannotRead, dataUrl, dragHasFiles, fitWithin, imageAlt, pastedImages, sniffMime, toBase64 } from "../src/state/images";

const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const bytes = (...b: number[]) => new Uint8Array(b);
const ascii = (s: string) => Array.from(s, (c) => c.charCodeAt(0));

describe("sniffMime: the type by the first bytes", () => {
  it("knows the four types", () => {
    expect(sniffMime(bytes(...PNG, 0))).toBe("image/png");
    expect(sniffMime(bytes(0xff, 0xd8, 0xff, 0xe0))).toBe("image/jpeg");
    expect(sniffMime(bytes(...ascii("GIF89a")))).toBe("image/gif");
    expect(sniffMime(bytes(...ascii("GIF87a")))).toBe("image/gif");
    expect(sniffMime(bytes(...ascii("RIFF"), 0, 0, 0, 0, ...ascii("WEBP")))).toBe("image/webp");
  });

  it("refuses anything else, SVG and a cut header included", () => {
    expect(sniffMime(bytes(...ascii("<svg xmlns")))).toBeNull();
    expect(sniffMime(bytes(...ascii("GIF88a")))).toBeNull();
    expect(sniffMime(bytes(...ascii("RIFF"), 0, 0, 0, 0, ...ascii("WAVE")))).toBeNull();
    expect(sniffMime(bytes(0x89, 0x50))).toBeNull();
    expect(sniffMime(bytes())).toBeNull();
  });
});

describe("fitWithin: the shrink to 2576 px", () => {
  it("keeps an image within the limit as it is", () => {
    expect(fitWithin(2576, 1000)).toEqual({ width: 2576, height: 1000 });
  });

  it("scales the longer side down to the limit, keeping the proportions", () => {
    expect(fitWithin(5152, 2000)).toEqual({ width: 2576, height: 1000 });
    expect(fitWithin(1000, 7728)).toEqual({ width: 333, height: LIMITS.side });
  });

  it("never draws a side of 0", () => {
    expect(fitWithin(100000, 1)).toEqual({ width: 2576, height: 1 });
  });
});

describe("boxWithin: a sent image's box", () => {
  it("fits within 240×180 and never grows", () => {
    expect(boxWithin(1280, 720)).toEqual({ width: 240, height: 135 });
    expect(boxWithin(720, 1280)).toEqual({ width: 101, height: 180 });
    expect(boxWithin(64, 64)).toEqual({ width: 64, height: 64 });
  });
});

describe("words", () => {
  it("names an image as the spec says", () => {
    expect(imageAlt(0, 2, 1280, 720, "image/png")).toBe("Image 1 of 2, 1280×720 PNG");
    expect(imageAlt(1, 2, 10, 10, "image/webp")).toBe("Image 2 of 2, 10×10 WebP");
  });

  it("refuses for a model that reads none with the provider's name", () => {
    expect(cannotRead("Demo")).toBe("Demo cannot read images");
    expect(WORDS.notImage).toBe("Only images can be attached for now");
  });
});

describe("dataUrl and toBase64", () => {
  it("encodes as standard base64", () => {
    expect(toBase64(bytes(...ascii("hello")))).toBe("aGVsbG8=");
    const big = new Uint8Array(100_000).fill(7);
    expect(atob(toBase64(big))).toHaveLength(100_000);
  });

  it("makes a data URL only of one of the four types and of base64", () => {
    expect(dataUrl("image/png", "aGVsbG8=")).toBe("data:image/png;base64,aGVsbG8=");
    expect(dataUrl("image/svg+xml", "aGVsbG8=")).toBeNull();
    expect(dataUrl("image/png", "x\"onerror=")).toBeNull();
    expect(dataUrl("toString", "aGVsbG8=")).toBeNull();
    expect(dataUrl(null, "aGVsbG8=")).toBeNull();
    expect(dataUrl("image/png", 3)).toBeNull();
  });
});

describe("pastedImages: what a paste attaches", () => {
  const clip = (text: string, files: Blob[]) => ({ getData: (t: string) => (t === "text/plain" ? text : ""), files });

  it("attaches the images of a clipboard with no text", () => {
    const png = new Blob([bytes(...PNG)], { type: "image/png" });
    expect(pastedImages(clip("", [png]))).toEqual([png]);
  });

  it("lets the text win when the clipboard holds both", () => {
    expect(pastedImages(clip("A1\tB1", [new Blob([], { type: "image/png" })]))).toEqual([]);
  });

  it("ignores a pasted file that is not an image", () => {
    expect(pastedImages(clip("", [new Blob(["x"], { type: "text/csv" })]))).toEqual([]);
  });

  it("opens the drop outline only for files", () => {
    expect(dragHasFiles(["Files"])).toBe(true);
    expect(dragHasFiles(["text/plain", "text/uri-list"])).toBe(false);
  });
});
