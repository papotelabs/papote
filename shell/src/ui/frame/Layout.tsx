// The frame's layout, in Tailwind: the window's column (top bar, page, status bar, phone bar), the
// shell's grid (the page, the splitter, the right side, the pane bar) and what each cell holds.
// Every frame (a workspace, Home, Settings) is drawn with these, so its panes sit alike.
//
// The panel's width and what the compact layout shows are the shell's data attributes, from
// state/layout.ts: `data-dock` (the splitter's width, or the wide preset) sets `--dock-w`, the
// panel's open width; `data-collapsed` takes the third column (`--dock-col`) to nothing while the
// panel keeps `--dock-w`, so it slides under the pane bar rather than squeezing its content;
// `data-phone` (page or side) says which one cell shows at compact width. The cells read them
// through `group/shell`. The column moves in `--panel-dur` (base.css: zero with Animate panels
// off or under reduced motion), and at once while the splitter is dragged.

import type { JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import { collapsed, dockWidth, phoneConvo, wide } from "../../state/layout";
import { useKeptScroll } from "../lib/keptScroll";
import { cx } from "../lib/native";

/**
 * The window: a column the height of the viewport, nothing spilling out of it. A phone's window
 * too short for the bars and a pane together (`short`, a phone sideways) scrolls instead: the
 * shell keeps the window's height (SHELL), the top bar scrolls away above it and the status and
 * bottom bars wait below it, so none of them covers the pane's foot (the composer's buttons).
 */
export const APP_FRAME = "relative flex flex-col block-dvh overflow-clip max-regular:short:overflow-y-auto";

/**
 * The shell's grid: the page, a column for the splitter (`auto`, empty: the splitter stands on the
 * start edge of each right pane, inside its landmark, PanelChrome.tsx), the panel (`--dock-w`) and
 * the pane bar; one column at compact width, at least the window's height in a short one (APP_FRAME
 * scrolls). The panel is 26rem (21rem below wide), 36rem (28rem) widened, the
 * splitter's width within the page's room, or nothing collapsed.
 */
const SHELL = cx(
  // `min-inline-0`: beside the tabs rail (WorkspaceView.tsx) the grid takes the room left, no more.
  "group/shell grid flex-1 min-block-0 min-inline-0 isolate grid-rows-[minmax(0,1fr)] max-regular:short:min-block-[100dvh]",
  "grid-cols-[minmax(0,1fr)_auto_var(--dock-col)_3.25rem] max-wide:grid-cols-[minmax(0,1fr)_auto_var(--dock-col)_3rem] max-regular:grid-cols-[minmax(0,1fr)]",
  "[--dock-w:26rem] max-wide:[--dock-w:21rem] data-[dock=wide]:[--dock-w:36rem] max-wide:data-[dock=wide]:[--dock-w:28rem]",
  "data-[dock=user]:[--dock-w:clamp(16rem,var(--dock-w-user),calc(100vw_-_28rem))]",
  "[--dock-col:var(--dock-w)] data-collapsed:[--dock-col:0px]",
  "transition-[grid-template-columns] duration-(--panel-dur) ease-out has-[>*>[data-dragging]]:transition-none",
);

/** How the panel's open width is chosen: the splitter's drag, then the preset. */
function dockState(): "user" | "wide" | undefined {
  if (dockWidth() !== null) return "user";
  return wide() ? "wide" : undefined;
}

export function FrameShell(props: { workspace?: string; home?: boolean; children: JSX.Element }) {
  return (
    <div
      class={SHELL}
      data-frame-shell=""
      data-workspace={props.workspace}
      data-home={props.home ? "" : undefined}
      data-dock={dockState()}
      data-collapsed={collapsed() ? "" : undefined}
      data-phone={phoneConvo() ? "side" : "page"}
    >
      {props.children}
    </div>
  );
}

/**
 * The page's cell. Its narrow layouts follow its own width, which the panel takes a share of
 * (container `page`), not the window's. `fixed`: the page does not scroll as a whole (a
 * workspace's work area scrolls inside). `main`: the cell is the page's `main` landmark, for a page
 * whose content draws none (a not-found screen); the others hold their own `main` (WorkArea,
 * Settings, Home). Hidden at compact width while the panel shows. `keep`: the name its scroll
 * place is kept under (ui/lib/keptScroll.ts), one per page, never a conversation's id; none keeps none.
 */
export function PageColumn(props: { fixed?: boolean; main?: boolean; keep?: string; children: JSX.Element }) {
  const scroll = useKeptScroll(() => (props.fixed === true ? undefined : props.keep));
  return (
    <Dynamic
      ref={scroll}
      component={props.main === true ? "main" : "div"}
      class={cx(
        // `flex-1`: outside the grid (an unknown address, right in the window's column) it fills the window.
        "@container/page relative col-start-1 row-start-1 flex min-block-0 min-inline-0 flex-1 flex-col max-regular:group-data-[phone=side]/shell:hidden",
        props.fixed ? "overflow-hidden" : "overflow-y-auto",
      )}
    >
      {props.children}
    </Dynamic>
  );
}

/**
 * A pane of the right side (the conversations panel, Activity, a plugin's pane), in the third
 * cell. Beside the page it keeps the open width (`--dock-w`) whatever the column's, so as the
 * column closes it slides under the pane bar (which covers it, z-6) and fades out, then is hidden
 * (`invisible`, once the fade is over: out of reach of Tab and screen readers); opening runs the
 * same backwards. At compact width the bottom bar shows it instead, and it is gone while the page shows.
 */
export const RIGHT_PANE = cx(
  "col-start-3 row-start-1 flex regular:min-inline-(--dock-w)",
  "transition-[opacity,visibility] duration-(--panel-fade) ease-out",
  "regular:group-data-collapsed/shell:invisible regular:group-data-collapsed/shell:opacity-0",
  "max-regular:col-start-1 max-regular:group-data-[phone=page]/shell:hidden",
);

/** The conversations' panel: stays mounted, and steps aside while another right pane (`data-pane`) shows. */
export const CONVERSATIONS_PANE = cx(RIGHT_PANE, "group-has-[>[data-pane]]/shell:hidden");
