// "Programs in <workspace>" on a plugin's store page (mockup generic/marketplace-plugin.html,
// #prog-ok…#det-done; wiki: Plugin sandbox › As built: Detect again): each granted program as
// last detected in the workspace (path, version, state), and Detect again
// (`plugin.detectPrograms`). Only for a plugin added to the workspace and granted programs. The
// grant keeps no time of the last detection, so the mockup's "Last detected 2 Nov, 10:41" is
// said only after a Detect again of this session.

import type { ProgramCheck } from "@bindings/ProgramCheck";
import { For, Show, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf } from "../../state/client";
import { pl } from "../../state/pluginLifeStrings";
import { detectPrograms, lastDetected, programLook } from "../../state/programs";
import { DETECT_ANCHOR, programAnchor } from "../../state/settingsAnchor";
import { Badge, Button, Glyph } from "../lib";
import { NMAIN, NMETA } from "../look";
import { MP_DETECT, MP_PROG, MP_PROG_PATH, MP_PROGS } from "./storeLook";

export function StorePrograms(props: { plugin: string; workspace: string; workspaceName: string; checks: readonly ProgramCheck[]; optional?: readonly string[] }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const latest = () => lastDetected(props.workspace, props.plugin);
  const checks = () => latest()?.checks ?? props.checks;
  const detect = async () => {
    setBusy(true);
    setError(null);
    try {
      await detectPrograms(props.workspace, props.plugin);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  const when = () => {
    const at = latest()?.at;
    return at === undefined ? null : new Date(at).toLocaleTimeString(undefined, { timeStyle: "short" });
  };
  return (
    <div class="flex flex-col gap-2 border-bs border-border pbs-3" data-part="programs">
      <h3 class="flex flex-wrap items-baseline gap-2">
        <Glyph name="square-terminal" /> {pl("prog.h", { workspace: props.workspaceName })}
        <span class="text-xs font-normal text-muted">{pl("prog.lede")}</span>
      </h3>
      <Show when={checks().length > 0} fallback={<p class="m-0 text-xs text-muted">{pl("prog.none", { workspace: props.workspaceName })}</p>}>
        <ul class={MP_PROGS}>
          <For each={checks()}>
            {(c) => {
              const look = () => programLook(c.state, props.optional?.includes(c.name) ?? false);
              return (
                <li class={MP_PROG} data-tone={look().frame ?? undefined} data-program={c.name} data-anchor={programAnchor(c.name)} data-program-state={c.state}>
                  <Glyph name="square-terminal" />
                  <div class={NMAIN}>
                    <b>
                      <span class="font-mono">{c.name}</span>
                      <Show when={c.requires}>{(r) => <span class="ms-2 font-mono text-xs font-normal text-muted">{r()}</span>}</Show>
                    </b>
                    <span class={NMETA}>
                      <Show when={c.path}>{(p) => <span class={MP_PROG_PATH}>{p()}</span>}</Show>
                      <Show when={c.version}>{(v) => <span>{c.path ? " · " : ""}{pl("prog.version", { version: v() })}</span>}</Show>
                      <Show when={(c.state === "too-old" || c.state === "too-new") && c.requires}>
                        {(r) => <span>, {pl("prog.needs", { range: r() })}</span>}
                      </Show>
                    </span>
                    <Show when={look().note}>{(n) => <span class={NMETA}>{n()}</span>}</Show>
                  </div>
                  <Badge tone={look().tone}>{look().badge}</Badge>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
      <div class={MP_DETECT} data-anchor={DETECT_ANCHOR}>
        <Button icon="refresh-cw" disabled={busy()} data-action="detect-programs" onPress={() => void detect()}>
          {busy() ? pl("prog.detecting") : pl("prog.detect")}
        </Button>
        <Show when={when()} fallback={<span>{pl("prog.detectNote")}</span>}>
          {(t) => <Badge tone="success">{pl("prog.detected", { time: t() })}</Badge>}
        </Show>
      </div>
      <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert">{pl("prog.detectFailed", { message: m() })}</p><InvestigateError surface="install" area="Plugin page: programs" message={pl("prog.detectFailed", { message: m() })} /></>}</Show>
    </div>
  );
}
