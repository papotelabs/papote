// The bridge for `ui-browser` (wiki: Browser plugin, piece 11): a page of the headless browser,
// drawn by ui/lib/Screencast.tsx from the core's stream. The view names whose page (`page`); the
// shell names the view it streams for, from where it mounted it (`ctx.view`), never the worker.
// The person's own page takes their pointer and keys (piece 10); an agent's is watched read-only.
// An agent's page keeps its agent's size, so it is drawn to the box's width and scrolls down.
// The view hears `live` when the page opens or closes and `error` when the stream is refused.

import { createEffect, createSignal, on } from "solid-js";
import { connection } from "../../state/client";
import type { ScreencastReader } from "../../state/screencast";
import { Screencast } from "../lib/Screencast";
import { fillOf, isAgentPage, pageOf, qualityOf } from "./browserPage";
import { flag, type Part } from "./remoteCtx";


export const Browser: Part = (props) => {
  const id = () => props.node.id;
  const page = () => pageOf(props.node.props.page);
  const label = () => (typeof props.node.props.label === "string" && props.node.props.label !== "" ? props.node.props.label : undefined);
  // Whether this stream holds the agent's page (piece 13): then it takes the person's input.
  const [held, setHeld] = createSignal(false);
  const take = (r: ScreencastReader) => {
    // The view asks with `takeOver`; the shell asks the server once the stream runs, and again
    // after the stream restarted (a resize), which released the page.
    createEffect(() => {
      const want = isAgentPage(page()) && flag(props.node.props.takeOver);
      if (r.state.phase !== "streaming" || want === r.state.held) return;
      r.takeOver(want);
    });
    createEffect(on(() => r.state.held, (h) => {
      setHeld(h);
      props.ctx.rt.event(id(), "held", { held: h });
    }, { defer: true }));
    createEffect(on(() => r.state.inputError, (message) => {
      if (message !== null && isAgentPage(page())) props.ctx.rt.event(id(), "error", { code: "take-over", message });
    }, { defer: true }));
    createEffect(on(() => r.state.live, (live) => {
      if (live !== null) props.ctx.rt.event(id(), "live", { live });
    }, { defer: true }));
    createEffect(on(() => r.state.phase, (phase) => {
      if (phase === "refused") props.ctx.rt.event(id(), "error", { code: "refused", message: r.state.error ?? "" });
    }, { defer: true }));
  };
  return (
    // A definite height, not a minimum: the picture fills 100% of it, which a min-height alone
    // leaves at zero (no size, so no stream). The window's height less the tab's bar, 20rem at least.
    // `ui-browser` marks the view as one that fills (tailwind.css's `fills`): the box then grows
    // into the room the page leaves instead of stopping at that height, which left a band under it.
    <div class="ui-browser relative inline-full flex-[1_1_auto]" style={{ "block-size": "max(20rem, calc(100dvh - 12rem))" }} data-browser="" ref={(el) => { props.ctx.setEl(id(), el); }}>
      <Screencast
        port={connection}
        workspace={props.ctx.workspace}
        plugin={props.ctx.plugin}
        view={props.ctx.view}
        page={page()}
        quality={qualityOf(props.node.props.quality)}
        label={label()}
        interactive={!isAgentPage(page()) || held()}
        fill={fillOf(page())}
        reader={take}
      />
    </div>
  );
};
