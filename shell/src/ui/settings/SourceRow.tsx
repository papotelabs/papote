// One saved source in Settings › Marketplace › Advanced › Sources (mockup settings-marketplace's
// `.mk-src`): its rank, name and kind, address, root fingerprint and the badge it grants, channel,
// State line, then Move up and down, Edit… (SourceEditDialog), on/off and Remove. The Papote
// catalogue can be turned off and its channel changed, never edited or removed; a derived row
// (added by the command line) is neither moved, edited, turned off nor removed. A local folder
// (saved or derived) has Reload (`plugin.sourceReload`, then the new permissions' confirmation). Departure from the mockup:
// the channel is a small select, not a read-only badge, because the server lets it change.

import type { SourceView } from "@bindings/SourceView";
import { For, Show, createMemo } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { rl } from "../../state/pluginReloadStrings";
import { GrantNewDialog } from "./GrantNewDialog";
import { createFolderReload } from "../../state/sourceReload";
import { moveSource, setSourceChannel, setSourceEnabled, sourcesState } from "../../state/pluginSources";
import { PAPOTE_BADGE, canEdit, elidedFingerprint } from "../../state/sourceEdit";
import { hasProblem, moveTarget, stateLine } from "../../state/sourceRows";
import { sx } from "../../state/sourceStrings";
import { Button, Glyph, IconButton, Select, SwitchControl } from "../lib";
import { cx } from "../lib/native";
import { BADGE_KIND, BADGE_NON } from "./look";
import {
  BADGE_ACCENT,
  BADGE_CUSTOM,
  BADGE_OFF,
  MK_ACTS,
  MK_ADDR,
  MK_ADDR_MONO,
  MK_CHANNEL,
  MK_FACTS,
  MK_FP,
  MK_LOCK,
  MK_MAIN,
  MK_MAIN_OFF,
  MK_NAME,
  MK_RANK,
  MK_ROW_ERR,
  MK_SRC,
  SRC_BAD,
  SRC_DOT,
  SRC_STATE,
} from "./marketLook";
import { CHANNELS } from "./SourceBadgeParts";

export function SourceRow(props: {
  view: SourceView;
  rank: number;
  /** The time the relative lines are counted from, ticking. */
  now: number;
  onRemove: (view: SourceView) => void;
  onEdit: (view: SourceView) => void;
  /** A plugin's name from its id, for Reload's lines and its confirmation. */
  nameOf: (key: string) => string;
}) {
  const reload = createFolderReload(() => props.view.id, () => props.view.name, (key) => props.nameOf(key));
  const busy = () => sourcesState.busy[props.view.id] === true;
  const error = () => sourcesState.errors[props.view.id];
  const line = createMemo(() => stateLine(props.view, props.now));
  const up = () => moveTarget(sourcesState.sources, props.view.id, "up");
  const down = () => moveTarget(sourcesState.sources, props.view.id, "down");
  const isLocal = () => props.view.kind === "local-folder";
  return (
    <li class={MK_SRC} data-source={props.view.id} data-state={props.view.state} aria-busy={busy() ? "true" : undefined}>
      <Show when={reload.asking()}>
        <GrantNewDialog grants={reload.grants()} nameOf={(key) => props.nameOf(key)} onClose={reload.answered} />
      </Show>
      <span class={MK_RANK} aria-label={sx("src.rank", { rank: props.rank })}>{props.rank}</span>
      <div class={cx(MK_MAIN, !props.view.enabled && MK_MAIN_OFF)}>
        <div class={MK_NAME}>
          <b>{props.view.name}</b>
          <span class={BADGE_KIND}>{sx(`kind.${props.view.kind}`)}</span>
          <Show when={props.view.builtIn}><span class={BADGE_ACCENT}>{sx("row.default")}</span></Show>
          <Show when={props.view.derived}><span class={BADGE_NON}>{sx("row.derived")}</span></Show>
          <Show when={!props.view.enabled}><span class={BADGE_OFF}>{sx("row.off")}</span></Show>
        </div>
        <Show
          when={props.view.address}
          fallback={<Show when={props.view.builtIn}><span class={MK_ADDR} data-part="address">{sx("row.noAddress")}</span></Show>}
        >
          {(address) => (
            <span class={MK_ADDR} data-part="address">
              <span class={MK_ADDR_MONO}>{address()}</span>
              <Show when={props.view.builtIn}> · {sx("row.buildAddress")}</Show>
            </span>
          )}
        </Show>
        <dl class={MK_FACTS}>
          <div data-fact="root">
            <dt>{isLocal() ? sx("fact.trust") : sx("fact.root")}</dt>
            <dd>
              <Show when={!isLocal()} fallback={<>{sx("trust.unsigned")} <span class={BADGE_NON}>{sx("trust.localBadge")}</span></>}>
                <Show when={props.view.rootFingerprint} fallback={<span class="text-muted">{props.view.builtIn && props.view.address === null ? sx("trust.noRoot") : sx("trust.notRead")}</span>}>
                  {(fp) => (
                    <>
                      <Glyph name="key" />
                      <span class={MK_FP} title={props.view.builtIn ? `${sx("trust.builtInTitle")}\n${fp()}` : fp()} data-part="fingerprint">{elidedFingerprint(fp(), 3)}</span>
                    </>
                  )}
                </Show>
                <Show when={props.view.badge} fallback={<span class="text-muted">{sx("trust.noBadge")}</span>}>
                  {(badge) => (
                    <>
                      {sx("trust.grants")}{" "}
                      <span class={badge() === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM} data-part="badge">{badge()}</span>
                    </>
                  )}
                </Show>
              </Show>
            </dd>
          </div>
          <Show when={!isLocal()}>
            <div data-fact="channel">
              <dt>{sx("fact.channel")}</dt>
              <dd class={MK_CHANNEL}>
                <Select
                  value={props.view.channel}
                  options={[...CHANNELS]}
                  disabled={busy()}
                  aria-label={sx("channel.label", { name: props.view.name })}
                  data-action="source-channel"
                  onChange={(v) => { if (v === "stable" || v === "beta") void setSourceChannel(props.view, v); }}
                />
              </dd>
            </div>
          </Show>
          <div data-fact="state">
            <dt>{sx("fact.state")}</dt>
            <dd class={cx(SRC_STATE, line().tone === "fail" && SRC_BAD)} data-part="state">
              <span class={SRC_DOT[line().tone]} aria-hidden="true" />
              <span>{line().text}</span>
            </dd>
          </div>
        </dl>
        <Show when={props.view.state === "not-configured"}>
          <span class="text-xs text-muted [overflow-wrap:anywhere]" data-part="not-configured">
            {sx("note.notConfigured", { url: "--catalogue-url", root: "--catalogue-root" })}
          </span>
        </Show>
        <Show when={hasProblem(props.view)}>
          <span class="text-xs text-muted">{sx("note.problem")}</span>
        </Show>
        <Show when={props.view.derived}>
          <span class={MK_LOCK}><Glyph name="lock" /><span>{sx("note.derived")}</span></span>
        </Show>
        <Show when={error()}>
          {(text) => <><span class={MK_ROW_ERR} role="alert" data-source-error={props.view.id}>{text()}</span><InvestigateError surface="settings" area="Marketplace sources" message={text()} details={{ Source: props.view.id }} /></>}
        </Show>
        <Show when={reload.summary()}>
          {(line) => <output class="text-xs" data-reload-summary="true">{line()}</output>}
        </Show>
        <For each={reload.errors()}>
          {(e) => <><span class="text-xs text-bad-text" role="alert" data-reload-error={e.key}>{e.text}</span><InvestigateError surface="settings" area="Marketplace sources: reload" message={e.text} plugin={e.key} details={{ Source: props.view.id }} /></>}
        </For>
        <Show when={reload.grants().length > 0 && !reload.asking()}>
          <span class="flex flex-wrap items-center gap-2 text-xs" data-reload-waiting="true">
            {rl("row.waiting")}
            <Button data-action="review-grant-new" onPress={reload.ask}>{rl("row.review")}</Button>
          </span>
        </Show>
      </div>
      <div class={MK_ACTS}>
        <Show when={!props.view.derived}>
          <IconButton
            icon="arrow-up"
            label={sx("act.up", { name: props.view.name })}
            disabled={busy() || up() === undefined}
            data-action="source-up"
            onPress={() => void moveSource(props.view, "up")}
          />
          <IconButton
            icon="arrow-down"
            label={sx("act.down", { name: props.view.name })}
            disabled={busy() || down() === undefined}
            data-action="source-down"
            onPress={() => void moveSource(props.view, "down")}
          />
        </Show>
        <Show when={canEdit(props.view)}>
          <Button
            emphasis="low"
            disabled={busy()}
            aria-haspopup="dialog"
            aria-label={sx("act.editLabel", { name: props.view.name })}
            data-action="source-edit"
            onPress={() => { props.onEdit(props.view); }}
          >
            {sx("act.edit")}
          </Button>
        </Show>
        <Show when={isLocal() && props.view.enabled}>
          <Button
            disabled={busy() || reload.busy()}
            aria-busy={reload.busy() ? "true" : undefined}
            title={rl("row.reloadTitle")}
            aria-label={rl("row.reloadLabel", { source: props.view.name })}
            data-action="reload-source"
            onPress={() => void reload.reload()}
          >
            {reload.busy() ? rl("row.reloading") : rl("row.reload")}
          </Button>
        </Show>
        <Show when={!props.view.derived}>
          <SwitchControl
            checked={props.view.enabled}
            labelHidden
            label={sx("act.toggle", { name: props.view.name })}
            disabled={busy()}
            data-action="source-enabled"
            onChange={(on) => void setSourceEnabled(props.view, on)}
          />
        </Show>
        <Show when={!props.view.derived}>
          <Button
            emphasis="low"
            disabled={busy() || props.view.builtIn}
            title={props.view.builtIn ? sx("act.removeBuiltIn") : undefined}
            aria-label={sx("act.removeLabel", { name: props.view.name })}
            data-action="source-remove"
            onPress={() => { props.onRemove(props.view); }}
          >
            {sx("act.remove")}
          </Button>
        </Show>
      </div>
    </li>
  );
}
