// `ui-video`'s answers (RemoteVideo.tsx) made `data:` URLs for a `<video>`: the page's policy allows
// `media-src data:` and not `blob:`, so data URLs it is. The checks are the contract's
// (`checkVideoAnswer`, @papote/plugin): WebM only, padded base64 only, a size cap. Pure.

import { checkVideoAnswer, type VideoErrorCode } from "@papote/plugin";

/** A `ui-video` handler's answer as the URL to draw, or why not. */
export type VideoUrl = { ok: true; url: string } | { ok: false; code: VideoErrorCode; message: string };

/** A `ui-video` handler's answer, checked against `MAX_VIDEO_BYTES`, as a `data:` URL. */
export function videoUrlOf(answer: unknown): VideoUrl {
  const checked = checkVideoAnswer(answer);
  return checked.ok ? { ok: true, url: `data:${checked.mime};base64,${checked.data}` } : checked;
}
