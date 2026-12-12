// The files of the workspace a Markdown text shows as images (state/markdown.ts's `fileImage`), as
// `data:` URLs for an `<img>`. The core has no method that reads a workspace file's bytes: they
// come from the Files plugin's handler `file.image { path }` (`plugin.call`), the one its own tab
// previews an image with. That handler resolves the path inside the workspace folder again, tells
// the type from the file's first bytes (PNG, JPEG, GIF, WebP, SVG) and refuses a file over
// 2.5 MiB; its answer is checked here as `ui-image`'s is (plugins/imageData.ts), and an SVG is
// only ever an `<img>`, so its scripts never run. In a workspace without the Files plugin the call
// fails and the image stays a placeholder.
//
// An answer is kept FRESH_MS: a text drawn again (a reply parsed again, a page opened again) asks
// once, and a file written again shows its new bytes soon after. A failure is not kept, and a
// reconnection forgets every answer.

import { imageUrlOf } from "../plugins/imageData";
import { connection } from "./client";
import { createPromiseCache } from "./promiseCache";

/** The plugin that reads a workspace file's bytes, and its handler. */
export const FILES_PLUGIN = "files";
export const IMAGE_HANDLER = "file.image";
/** How long an answer is kept. */
export const FRESH_MS = 30_000;
/** Images kept, newest last; the oldest goes past this many (each is at most 3.4 MiB of base64). */
const MAX_CACHED = 24;

/** Asks for the image at `path` of `workspace`: the handler's answer, as it came. */
export type ImageCall = (workspace: string, path: string) => Promise<unknown>;

export interface WorkspaceImagesOptions {
  /** Called once with what forgets every answer (a reconnection). */
  forgetOn?: (clear: () => void) => void;
  /** Runs `fn` after `ms`; `setTimeout` by default. */
  later?: (fn: () => void, ms: number) => void;
}

export interface WorkspaceImages {
  /**
   * The image at `path` (from the root of `workspace`) as a `data:` URL; null when the answer is
   * no image the shell shows. Rejects when the call fails (no such file, no Files plugin).
   */
  get(workspace: string, path: string): Promise<string | null>;
}

export function createWorkspaceImages(call: ImageCall, options: WorkspaceImagesOptions = {}): WorkspaceImages {
  const later = options.later ?? ((fn, ms) => { setTimeout(fn, ms); });
  const cache = createPromiseCache<string | null>({
    max: MAX_CACHED,
    keep: (url) => url !== null,
    ...(options.forgetOn ? { forgetOn: options.forgetOn } : {}),
  });
  return {
    get(workspace, path) {
      const key = `${workspace}\n${path}`;
      const forgetLater = () => { later(() => { cache.forget((k) => k === key); }, FRESH_MS); };
      return cache.get(key, () => {
        const loading = call(workspace, path).then((answer) => {
          const image = imageUrlOf(answer);
          return image.ok ? image.url : null;
        });
        loading.then(forgetLater, () => undefined);
        return loading;
      });
    },
  };
}

const shared = createWorkspaceImages(
  async (workspace, path) => (await connection.request("plugin.call", { workspace, plugin: FILES_PLUGIN, handler: IMAGE_HANDLER, args: { path } })).value,
  { forgetOn: (clear) => { connection.onReady(clear); } },
);

/** The image at `path` of `workspace`, through the Files plugin; see {@link WorkspaceImages.get}. */
export function workspaceImage(workspace: string, path: string): Promise<string | null> {
  return shared.get(workspace, path);
}
