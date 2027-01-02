// The boot screen's moving part (mockup papote/generic, boot.html): under the loader and the
// wordmark, which index.html draws before the bundle loads, one of three things:
// - starting: one quiet status line, the step under way;
// - taking longer than usual (15 s on one step): the step, a hint, Show details with the log;
// - couldn't start: the reason, Retry and Open logs. The loader stands still (boot.css, :has).

import { For, Match, Show, Switch } from "solid-js";
import { keptRead, keptSignal } from "../../state/kept";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import { failureReason, formatLogLine, stepText, waitingLine } from "../../state/boot";
import type { Boot } from "../../state/bootController";
import { Button } from "../lib";

export function BootPanel(props: { boot: Boot }) {
  const status = () => props.boot.status();
  const reason = () => failureReason(status());
  return (
    <Switch>
      <Match when={reason()}>
        {(why) => <BootFailed boot={props.boot} reason={why()} />}
      </Match>
      <Match when={props.boot.slow()}>
        <BootSlow boot={props.boot} />
      </Match>
      <Match when={true}>
        <p class="boot-status" role="status" aria-live="polite" data-boot-state="starting">
          {/* A new step fades in; the plugins' count updates in place. */}
          <Show when={status()?.step ?? "server"} keyed>
            {(step) => <span data-step={step}>{stepText(status())}</span>}
          </Show>
        </p>
      </Match>
    </Switch>
  );
}

/** Show details, as the person last left it on this machine. */
const [detailsOpen, setDetailsOpen] = keptSignal("frame.boot.details", false, keptRead.boolean);

function BootSlow(props: { boot: Boot }) {
  const open = detailsOpen;
  const toggle = () => { setDetailsOpen(!open()); };
  const log = () => props.boot.status()?.log ?? [];
  const waiting = () => {
    const w = props.boot.waiting();
    const step = props.boot.status()?.step ?? "server";
    return w ? waitingLine(step, w.text, w.sinceMs, w.elapsedMs) : null;
  };
  return (
    // Only the step line is live: the log under Show details grows by the line, and is read on demand.
    <div class="boot-slow" data-boot-state="slow">
      <output class="boot-now">{stepText(props.boot.status())}</output>
      <p class="boot-hint">
        This is taking longer than usual.{" "}
        <Button
          emphasis="low"
          aria-expanded={open()}
          aria-controls="boot-log"
          onPress={toggle}
        >
          {open() ? "Hide details" : "Show details"}
        </Button>
      </p>
      <Show when={open()}>
        {/* Focusable: it scrolls, and a keyboard must reach it. */}
        <pre class="boot-log" id="boot-log" role="region" {...SCROLL_FOCUS} aria-label="Start-up log">
          <For each={log()}>
            {(line) => (
              <>
                <span classList={{ warn: line.level === "warn" }}>{formatLogLine(line)}</span>
                {"\n"}
              </>
            )}
          </For>
          <Show when={waiting()}>{(text) => <span class="warn">{text()}</span>}</Show>
        </pre>
      </Show>
    </div>
  );
}

function BootFailed(props: { boot: Boot; reason: string }) {
  const logFile = () => props.boot.status()?.logFile ?? null;
  return (
    <div class="boot-fail" role="alert" data-boot-state="failed">
      <p class="boot-why"><b>Papote couldn't start:</b> {props.reason}</p>
      <div class="boot-acts">
        <Button
          size="large"
          tone="primary"
          data-boot-action="retry"
          disabled={props.boot.retrying()}
          onPress={() => void props.boot.retry()}
        >
          {props.boot.retrying() ? "Retrying…" : "Retry"}
        </Button>
        <Button
          size="large"
          data-boot-action="open-logs"
          title={logFile() ? `Opens ${logFile() ?? ""}` : "Opens papote.log"}
          onPress={() => void props.boot.openLogs()}
        >
          Open logs
        </Button>
      </div>
      <Show when={props.boot.actionError()}>
        {(error) => <p class="boot-err" data-boot-error>{error()}</p>}
      </Show>
    </div>
  );
}
