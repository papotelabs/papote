// A command's full output, saved by the core before anything was cut (`out_<n>`), read a page at
// a time with `conversation.output` (at most 5,000 lines a page). Opened from a command's step.
// The page asked last wins: an answer for a page no longer wanted is dropped. Its right-click menu
// is the step's: Copy command, Copy output | Hide output.

import type { OutputPage } from "@bindings/OutputPage";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import { Match, Show, Switch, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { RpcFailure, codes } from "../../api/rpc";
import { connection, messageOf } from "../../state/client";
import { dmt } from "../../state/dockMenuStrings";
import { OUTPUT_PAGE_LINES, commandLine, exitOf, neighbours, pageWords, type LineRange } from "../../state/command";
import { Loader } from "../brand/Loader";
import { EXIT_CHIP, OUT_BODY, OUT_FOOT, OUT_HEAD, OUT_TEXT } from "./commandLook";
import { Button, Dialog } from "../lib";
import { commandMenu } from "./dockMenuDecls";

type Load = { status: "loading" } | { status: "ready"; page: OutputPage } | { status: "error"; message: string };

function errorWords(err: unknown): string {
  if (err instanceof RpcFailure && err.code === codes.notFound) return "This output is no longer kept.";
  return messageOf(err);
}

export function OutputViewer(props: { conversation: string; output: string; argv: readonly string[]; onClose: () => void }) {
  const [load, setLoad] = createSignal<Load>({ status: "loading" });
  let asked = 0;
  const fetchPage = (range: LineRange | null) => {
    const mine = ++asked;
    setLoad({ status: "loading" });
    const params = range === null
      ? { conversation: props.conversation, output: props.output, from: 1, to: OUTPUT_PAGE_LINES }
      : { conversation: props.conversation, output: props.output, from: range.from, to: range.to };
    connection.request("conversation.output", params).then(
      (page) => { if (mine === asked) setLoad({ status: "ready", page }); },
      (err: unknown) => { if (mine === asked) setLoad({ status: "error", message: errorWords(err) }); },
    );
  };
  onMount(() => { fetchPage(null); });
  const ready = () => {
    const l = load();
    return l.status === "ready" ? l.page : null;
  };
  const failed = () => {
    const l = load();
    return l.status === "error" ? l.message : null;
  };
  const near = () => {
    const p = ready();
    return p === null ? { prev: null, next: null } : neighbours(p);
  };
  return (
    <Dialog open title="Command output" size="wide" data-dialog="command-output" data-output={props.output} onClose={() => { props.onClose(); }}>
      <div
        class={OUT_BODY}
        ref={(el) => {
          commandMenu(el, () => ({ conversation: props.conversation, output: props.output, argv: props.argv, open: true }), () => { props.onClose(); });
        }}
      >
        <p class={OUT_HEAD}>
          <span class="font-mono text-text [overflow-wrap:anywhere]">{commandLine(props.argv)}</span>
          <Show when={ready()}>
            {(p) => (
              <>
                <span class={EXIT_CHIP[exitOf(p().exitCode).tone]}>{exitOf(p().exitCode).text}</span>
                <span>{pageWords(p())}</span>
              </>
            )}
          </Show>
          <span class="font-mono">{props.output}</span>
        </p>
        <Switch>
          <Match when={load().status === "loading"}>
            <output class="flex items-center gap-2 text-xs text-muted"><Loader size={16} decorative /> {dmt("output.loading")}</output>
          </Match>
          <Match when={failed()}>
            {(m) => <><p class="text-xs text-bad-text" role="alert" data-output-error="">The output could not be read: {m()}</p><InvestigateError surface="conversation-panel" area="Output viewer" message={`The output could not be read: ${m()}`} /></>}
          </Match>
          <Match when={ready()}>
            {(p) => (
              <Show when={p().totalLines > 0} fallback={<p class="text-xs text-muted">The command printed nothing.</p>}>
                <pre class={OUT_TEXT} role="region" {...SCROLL_FOCUS} aria-label={`Output, ${pageWords(p())}`} data-output-text="">{p().text}</pre>
              </Show>
            )}
          </Match>
        </Switch>
      </div>
      <div class={OUT_FOOT}>
        <Button icon="arrow-left" disabled={near().prev === null} data-action="output-prev" onPress={() => { fetchPage(near().prev); }}>
          Previous {OUTPUT_PAGE_LINES.toLocaleString()} lines
        </Button>
        <Button icon="arrow-right" disabled={near().next === null} data-action="output-next" onPress={() => { fetchPage(near().next); }}>
          Next lines
        </Button>
        <Show when={failed() !== null}>
          <Button data-action="output-retry" onPress={() => { fetchPage(null); }}>Retry</Button>
        </Show>
      </div>
    </Dialog>
  );
}
