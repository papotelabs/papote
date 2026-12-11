// Images a plugin gives the shell, made `data:` URLs for an `<img>`: the store page's assets and
// logos (`plugin.asset`) and `ui-image`'s answers (RemoteImage.tsx). The page's CSP allows `data:`
// images and not `blob:`, so data URLs it is, and there is nothing to revoke. The checks are the
// contract's (`checkImageAnswer`, @papote/plugin): five image types, SVG only ever as an image and
// never inline, padded base64 only (nothing that could break out of the URL), a size cap. Pure.

import { checkImageAnswer, type ImageCheck, type ImageErrorCode } from "@papote/plugin";
import type { PluginAssetResult } from "@bindings/PluginAssetResult";

/** Largest asset shown, in base64 characters (6 MiB of image). */
export const MAX_ASSET_BASE64 = 8 * 1024 * 1024;
const MAX_ASSET_BYTES = (MAX_ASSET_BASE64 / 4) * 3;

const urlOf = (c: Extract<ImageCheck, { ok: true }>): string => `data:${c.mime};base64,${c.data}`;

/** A `data:` URL for `<img src>` from `plugin.asset`'s answer; null for anything the checks refuse. */
export function imageDataUrl(asset: Pick<PluginAssetResult, "mime" | "data">): string | null {
  const checked = checkImageAnswer(asset, MAX_ASSET_BYTES);
  return checked.ok ? urlOf(checked) : null;
}

/** A `ui-image` handler's answer as the URL to draw, or why not. */
export type ImageUrl = { ok: true; url: string } | { ok: false; code: ImageErrorCode; message: string };

/** A `ui-image` handler's answer, checked against `MAX_IMAGE_BYTES`, as a `data:` URL. */
export function imageUrlOf(answer: unknown): ImageUrl {
  const checked = checkImageAnswer(answer);
  return checked.ok ? { ok: true, url: urlOf(checked) } : checked;
}
