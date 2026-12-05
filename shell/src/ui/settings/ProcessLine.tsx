// A plugin's process in a workspace, on one line (mockups generic/plugin-settings.html #ps-run…
// #ps-fail and settings-workspace.html's plugin list): running, stopped for being idle (not an
// error, it starts again when needed), failed with Reload, or not started. The PluginView carries
// no start time, last use or exit code, so the mockup's "since 09:14 · last used 2 min ago" is
// not drawn. A running plugin whose manifest sets `backend.keepAlive` gets the "keeps running" badge.

import type { PluginView } from "@bindings/PluginView";
import { Match, Show, Switch } from "solid-js";
import { pl } from "../../state/pluginLifeStrings";
import { Button } from "../lib";
import { BADGE, DOT_RUN } from "../look";
import { createPluginReload } from "../plugins/pluginReload";
import { SX_DOT_FAIL, SX_DOT_IDLE, SX_DOT_OFF, SX_PSTATE } from "../secrets/look";

export function ProcessLine(props: {
  plugin: PluginView;
  workspace: string;
  /** Says "in <workspace>" after the state when given. */
  workspaceName?: string;
  idleMinutes: number;
}) {
  const { busy, error, reload } = createPluginReload(() => props.workspace, () => props.plugin.id);
  const where = () => (props.workspaceName === undefined ? null : pl("state.in", { workspace: props.workspaceName }));
  const idleTitle = () => {
    const minutes = props.idleMinutes;
    if (minutes <= 0) return pl("state.stoppedIdleTitleNever");
    const one = new Intl.PluralRules().select(minutes) === "one";
    return pl(one ? "state.stoppedIdleTitleOne" : "state.stoppedIdleTitle", { minutes });
  };
  return (
    <span class={`sx-pstate ${SX_PSTATE}`} data-state={props.plugin.state} data-process={props.plugin.id}>
      <Switch>
        <Match when={props.plugin.state === "running"}>
          <span class={DOT_RUN} aria-hidden="true" />
          <b>{pl("state.running")}</b>
          <Show when={where()}>{(w) => <span>{w()}</span>}</Show>
          <Show when={props.plugin.keepAlive}>
            <span class={BADGE} data-badge="keeps-running" title={pl("state.keepsTitle")}>{pl("state.keeps")}</span>
          </Show>
        </Match>
        <Match when={props.plugin.state === "starting"}>
          <span class={DOT_RUN} aria-hidden="true" />
          <b>{pl("state.starting")}</b>
          <Show when={where()}>{(w) => <span>{w()}</span>}</Show>
        </Match>
        <Match when={props.plugin.state === "stopped-idle"}>
          <span class={SX_DOT_IDLE} aria-hidden="true" />
          <b title={idleTitle()}>{pl("state.stoppedIdle")}</b>
          <Show when={where()}>{(w) => <span>{w()}</span>}</Show>
          <span>· {pl("state.stoppedIdleMeta")}</span>
          <span class="sr-only">{idleTitle()}</span>
        </Match>
        <Match when={props.plugin.state === "failed"}>
          <span class={SX_DOT_FAIL} aria-hidden="true" />
          <b>{pl("state.failed")}</b>
          <Show when={where()}>{(w) => <span>{w()}</span>}</Show>
          <span class="[overflow-wrap:anywhere]">· {error() ?? props.plugin.error ?? pl("state.failedMeta")}</span>
          <Button tone="danger" disabled={busy()} data-action="reload-plugin" onPress={() => void reload()}>
            {busy() ? pl("state.reloading") : pl("state.reload")}
          </Button>
        </Match>
        <Match when={props.plugin.state === "no-backend"}>
          <span class={SX_DOT_OFF} aria-hidden="true" />
          <b>{pl("state.noBackend")}</b>
          <span>· {pl("state.noBackendMeta")}</span>
        </Match>
        <Match when={true}>
          <span class={SX_DOT_OFF} aria-hidden="true" />
          <b>{pl("state.idle")}</b>
          <Show when={where()}>{(w) => <span>{w()}</span>}</Show>
          <span>· {pl("state.idleMeta")}</span>
        </Match>
      </Switch>
    </span>
  );
}
