// `ui-image` in the contract (packages/plugin/src/image.ts): its entry in COMPONENTS, its props and
// events as types, the cap, and the checks the shell runs on the props and on a handler's answer.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import {
  IMAGE_BACKDROPS,
  IMAGE_FITS,
  IMAGE_MIME_TYPES,
  MAX_IMAGE_BYTES,
  base64Bytes,
  checkImageAnswer,
  imagePropsProblem,
  type ImageEvents,
  type ImageProps,
} from "../src/image";
import * as sdk from "../src/index";

/** `n` zero bytes as padded base64 (each 3 bytes are 4 `A`s). */
const b64 = (n: number): string => "AAAA".repeat(Math.floor(n / 3)) + (["", "AA==", "AAA="][n % 3] ?? "");

describe("ui-image's entry", () => {
  it("takes label, source, args, rev, fit, backdrop and zoom; sends load, error and the pointer's events; holds no children", () => {
    expect(COMPONENTS["ui-image"]).toEqual({
      props: ["label", "source", "args", "rev", "fit", "backdrop", "zoom"],
      events: ["load", "error", "click", "drag", "dragend", "wheel"],
      children: false,
    });
    expectTypeOf<ComponentProps["ui-image"]>().toEqualTypeOf<ImageProps>();
    expectTypeOf<ComponentEvents["ui-image"]>().toEqualTypeOf<ImageEvents>();
    expectTypeOf<ImageEvents["load"]>().toEqualTypeOf<{ width: number; height: number }>();
  });

  it("exports the cap and the lists from the package's root", () => {
    expect(MAX_IMAGE_BYTES).toBe(2_621_440);
    expect(sdk.MAX_IMAGE_BYTES).toBe(MAX_IMAGE_BYTES);
    expect(sdk.checkImageAnswer).toBe(checkImageAnswer);
    expect(IMAGE_MIME_TYPES).toEqual(["image/png", "image/jpeg", "image/webp", "image/gif", "image/svg+xml"]);
    expect(IMAGE_FITS).toEqual(["contain", "none"]);
    expect(IMAGE_BACKDROPS).toEqual(["plain", "checker"]);
  });

  it("keeps a handler's answer at the cap under its 4 MiB line", () => {
    expect(Math.ceil(MAX_IMAGE_BYTES / 3) * 4).toBeLessThan(4 * 1024 * 1024 - 1024);
  });
});

describe("imagePropsProblem", () => {
  it("passes the props Files gives", () => {
    expect(imagePropsProblem({ label: "logo.png", source: "preview.image", args: { path: "a/logo.png" }, rev: "v3" })).toBeNull();
    expect(imagePropsProblem({ label: "x", source: "image", rev: 7, fit: "none", backdrop: "checker" })).toBeNull();
  });

  it("refuses a missing or blank label", () => {
    expect(imagePropsProblem({ source: "image" })).toMatch(/label/);
    expect(imagePropsProblem({ label: "  ", source: "image" })).toMatch(/label/);
  });

  it("refuses a source that is no handler name", () => {
    for (const source of [undefined, "", "1x", "a..b", "a/b", "files.read; rm", 3]) {
      expect(imagePropsProblem({ label: "x", source })).toMatch(/source/);
    }
  });

  it("refuses args that are not an object, and a rev neither text nor a finite number", () => {
    expect(imagePropsProblem({ label: "x", source: "image", args: [1] })).toMatch(/args/);
    expect(imagePropsProblem({ label: "x", source: "image", args: "p" })).toMatch(/args/);
    expect(imagePropsProblem({ label: "x", source: "image", rev: Number.NaN })).toMatch(/rev/);
    expect(imagePropsProblem({ label: "x", source: "image", rev: { v: 1 } })).toMatch(/rev/);
  });

  it("leaves an unknown fit or backdrop to fall back", () => {
    expect(imagePropsProblem({ label: "x", source: "image", fit: "cover", backdrop: "red" })).toBeNull();
  });
});

describe("checkImageAnswer", () => {
  it("takes the five types, in any case, and counts the decoded bytes", () => {
    for (const mime of IMAGE_MIME_TYPES) expect(checkImageAnswer({ mime, data: b64(5) })).toEqual({ ok: true, mime, data: b64(5), bytes: 5 });
    expect(checkImageAnswer({ mime: " IMAGE/SVG+XML ", data: "PHN2Zz4=" })).toMatchObject({ ok: true, mime: "image/svg+xml", bytes: 5 });
  });

  it("refuses an answer that is not { mime, data }", () => {
    for (const answer of [null, "x", [], { mime: "image/png" }, { data: "AAAA" }, { mime: 1, data: "AAAA" }]) {
      expect(checkImageAnswer(answer)).toMatchObject({ ok: false, code: "bad-answer" });
    }
  });

  it("refuses a type that is not one of the five", () => {
    for (const mime of ["text/html", "image/png;x=1", "image/bmp", "application/xml", ""]) {
      expect(checkImageAnswer({ mime, data: "AAAA" })).toMatchObject({ ok: false, code: "bad-mime" });
    }
  });

  it("refuses data that is not padded base64, which could break out of the URL", () => {
    for (const data of ["", "AA", "AAA", "AA\"onerror=alert(1)", "AA,<svg>", "AA==AA==", "A A=", "AAAA\n"]) {
      expect(checkImageAnswer({ mime: "image/png", data })).toMatchObject({ ok: false, code: "bad-base64" });
    }
  });

  it("takes the cap and refuses a byte over it", () => {
    expect(checkImageAnswer({ mime: "image/png", data: b64(MAX_IMAGE_BYTES) })).toMatchObject({ ok: true, bytes: MAX_IMAGE_BYTES });
    expect(checkImageAnswer({ mime: "image/png", data: b64(MAX_IMAGE_BYTES + 1) })).toMatchObject({ ok: false, code: "too-large", message: "The image is over 2.5 MB." });
    expect(checkImageAnswer({ mime: "image/png", data: b64(10) }, 9)).toMatchObject({ ok: false, code: "too-large" });
  });

  it("counts padding out of the decoded size", () => {
    expect([b64(1), b64(2), b64(3)].map(base64Bytes)).toEqual([1, 2, 3]);
  });
});
