// `ui-frame`'s contract: a page of another site embedded in a view (wiki: Plugin sandbox › ui-frame and frames; and
// 3c). The shell draws it only for an `http:` or `https:` origin the plugin's grant has in
// `permissions.embed` (exact, or `:*` for any port), never Papote's own; any other `src` is drawn
// as a refusal line and answered with an `error` of code `bad-frame`.

/**
 * The props of a `ui-frame`. `title` names it for a screen reader and is required. `height` is in
 * rem, 4 to 80, and leaves the page's layout as it is. Without it the frame fills its box; as the
 * body of a tab's view (under the view's root or its stacks, up to three deep) it takes the room the
 * page leaves, edge to edge, at any window size, as `ui-browser` does. `allow` lists permission policy features
 * (`fullscreen`, `clipboard-write`); only those the manifest's `frames` allows for the origin are
 * given. A plugin's frame is sandboxed (scripts, forms, popups, its own origin) unless the plugin
 * is a power plugin; a power plugin's is sandboxed only with `sandbox: true`.
 */
export interface FrameProps {
  src: string;
  title: string;
  height?: number;
  allow?: string[];
  sandbox?: boolean;
}

/** The bounds of a `ui-frame`'s `height`, in rem. */
export const FRAME_HEIGHT = { min: 4, max: 80 } as const;
