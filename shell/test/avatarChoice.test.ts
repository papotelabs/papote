// A workspace's chosen avatar (ui/brand/avatarChoice.ts): what is drawn for it, the New figure pick,
// and the steps from a canvas's data: URL to what settings.set takes.

import { describe, expect, it } from "vitest";
import {
  AVATAR_IMAGE_MAX_BYTES,
  avatarShown,
  base64Bytes,
  centreSquare,
  differentFigure,
  encodeAvatar,
  splitDataUrl,
} from "../src/ui/brand/avatarChoice";
import { AVATAR_COLOURINGS, AVATAR_FIGURES, workspaceFace } from "../src/ui/brand/avatarFace";

describe("avatarShown", () => {
  it("draws the slug's face when none is stored, or the field is missing", () => {
    expect(avatarShown("assistant", null)).toEqual({ kind: "face", face: workspaceFace("assistant") });
    expect(avatarShown("assistant", undefined)).toEqual({ kind: "face", face: workspaceFace("assistant") });
  });

  it("draws the stored figure in its colouring", () => {
    expect(avatarShown("assistant", { kind: "figure", figure: "swan", colouring: "honey" }))
      .toEqual({ kind: "face", face: { figure: "swan", colouring: "honey" } });
  });

  it("draws a stored image as a data: URL", () => {
    expect(avatarShown("x", { kind: "image", mime: "image/webp", data: "UklGRg==" }))
      .toEqual({ kind: "image", src: "data:image/webp;base64,UklGRg==" });
  });
});

describe("differentFigure", () => {
  const steps = (n: number) => Array.from({ length: n }, (_, i) => (i + 0.5) / n);

  it("never picks the figure shown, whatever the random number", () => {
    const shown = avatarShown("x", { kind: "figure", figure: "fox", colouring: "iris" });
    for (const r of [...steps(39), 0.999999]) {
      expect(differentFigure(shown, () => r)).not.toEqual({ figure: "fox", colouring: "iris" });
    }
  });

  it("reaches every other one of the 40", () => {
    const shown = avatarShown("assistant", null);
    const seen = new Set(steps(39).map((r) => JSON.stringify(differentFigure(shown, () => r))));
    expect(seen.size).toBe(39);
    expect(seen.has(JSON.stringify(workspaceFace("assistant")))).toBe(false);
  });

  it("may pick any of the 40 when an image is shown", () => {
    const shown = avatarShown("x", { kind: "image", mime: "image/png", data: "AA==" });
    const seen = new Set(steps(40).map((r) => JSON.stringify(differentFigure(shown, () => r))));
    expect(seen.size).toBe(AVATAR_FIGURES.length * AVATAR_COLOURINGS.length);
  });
});

describe("splitDataUrl and base64Bytes", () => {
  it("takes the type and the plain base64 off a data: URL", () => {
    expect(splitDataUrl("data:image/png;base64,iVBORw0KGgo=")).toEqual({ mime: "image/png", data: "iVBORw0KGgo=" });
  });

  it("refuses text that is not a base64 data: URL", () => {
    expect(splitDataUrl("iVBORw0KGgo=")).toBeNull();
    expect(splitDataUrl("data:image/png,raw")).toBeNull();
    expect(splitDataUrl("data:,")).toBeNull();
    expect(splitDataUrl("data:image/png;base64,")).toBeNull();
  });

  it("counts the decoded bytes, padding left out", () => {
    expect(base64Bytes("AAAA")).toBe(3);
    expect(base64Bytes("AAA=")).toBe(2);
    expect(base64Bytes("AA==")).toBe(1);
  });
});

describe("centreSquare", () => {
  it("cuts the middle of a wide image and draws it at 256", () => {
    expect(centreSquare(1000, 600)).toEqual({ sx: 200, sy: 0, side: 600, out: 256 });
  });

  it("cuts the middle of a tall image", () => {
    expect(centreSquare(300, 501)).toEqual({ sx: 0, sy: 100, side: 300, out: 256 });
  });

  it("does not enlarge a small image", () => {
    expect(centreSquare(64, 80)).toEqual({ sx: 0, sy: 8, side: 64, out: 64 });
  });
});

describe("encodeAvatar", () => {
  const url = (mime: string, bytes: number) => `data:${mime};base64,${"A".repeat(Math.ceil((bytes * 4) / 3 / 4) * 4)}`;

  it("takes WebP when the canvas writes it", () => {
    const avatar = encodeAvatar((mime) => url(mime, 1000));
    expect(avatar).toMatchObject({ kind: "image", mime: "image/webp" });
  });

  it("falls back to PNG when the canvas writes PNG for WebP", () => {
    const asked: string[] = [];
    const avatar = encodeAvatar((mime) => { asked.push(mime); return url("image/png", 1000); });
    expect(asked.slice(0, 2)).toEqual(["image/webp", "image/png"]);
    expect(avatar).toMatchObject({ kind: "image", mime: "image/png" });
  });

  it("lowers the quality while the image is over the limit", () => {
    const tries: (number | undefined)[] = [];
    const avatar = encodeAvatar((mime, quality) => {
      tries.push(quality);
      return url(mime, quality !== undefined && quality <= 0.5 ? 1000 : AVATAR_IMAGE_MAX_BYTES + 1);
    });
    expect(avatar).toMatchObject({ kind: "image", mime: "image/webp" });
    expect(tries.at(-1)).toBe(0.5);
  });

  it("gives up when nothing fits", () => {
    expect(encodeAvatar((mime) => url(mime, AVATAR_IMAGE_MAX_BYTES + 1))).toBeNull();
  });

  it("sends plain base64, no data: prefix", () => {
    const avatar = encodeAvatar((mime) => `data:${mime};base64,UklGRg==`);
    expect(avatar).toEqual({ kind: "image", mime: "image/webp", data: "UklGRg==" });
  });
});
