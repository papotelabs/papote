// One provider of Settings › Providers & models: its dot, name, kind and status; how it was found;
// its models; the default mark and why; an API provider's key (ProviderKey.tsx); and Make default
// on an available row. The words are in
// state/providerStrings.ts, the readings in state/providers.ts.

import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import type { Tone } from "@papote/plugin";
import { Show } from "solid-js";
import { providerDot } from "../../state/pame";
import { pt } from "../../state/providerStrings";
import { kindLabel, modelsText, offersMakeDefault, reasonLine, stateLabel, type KeyError, type ProvidersBusy } from "../../state/providers";
import { provDot } from "../dock/look";
import { Badge, Button } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { NMAIN } from "../look";
import { ProviderKey } from "./ProviderKey";
import { providerEntries } from "./settingsMenus";
import { BADGE_NON, PV_DETAIL, PV_DOT_PLACE, PV_LINE, PV_NAME, PV_ROW, PV_ROW_DEFAULT } from "./look";

const STATE_TONE: Record<ProviderState, Tone> = { available: "success", "not-configured": "warning", "not-supported-yet": "neutral" };

export function ProviderRow(props: {
  row: ProviderStatus;
  view: ProvidersView;
  busy: ProvidersBusy | null;
  /** The id of the line that says why the buttons are off, while a force is in effect. */
  forcedNote: string | undefined;
  /** This row's failed save or removal of its key. */
  keyError: KeyError | null;
  /** This row's key was just saved or removed. */
  keyDone: { remove: boolean } | null;
  onMakeDefault: (provider: string) => void;
  /** Saves the row's API key, or removes it with null (`providers.setKey`). */
  onSetKey: (provider: string, key: string | null) => Promise<boolean>;
  /** After the store was unlocked from the row's key: the page lists the providers again. */
  onUnlocked: () => void;
  /** The page's Detect, offered again in the row's right-click menu. */
  onDetect: () => void;
}) {
  const saving = () => props.busy?.kind === "default" && props.busy.provider === props.row.id;
  const models = () => modelsText(props.row);
  return (
    <li
      class={props.row.isDefault ? PV_ROW_DEFAULT : PV_ROW}
      data-provider={props.row.id}
      data-state={props.row.state}
      ref={(el) => {
        contextMenu(el, () => providerEntries(
          { busy: props.busy !== null, forced: props.view.forcedBy !== null, offersDefault: offersMakeDefault(props.view, props.row) },
          { detect: props.onDetect, makeDefault: () => { props.onMakeDefault(props.row.id); } },
        ));
      }}
    >
      <span class={cx(provDot(providerDot(props.row.id)), PV_DOT_PLACE)} aria-hidden="true" />
      <div class={NMAIN}>
        <div class={PV_NAME}>
          <b>{props.row.label}</b>
          <span class={BADGE_NON}>{kindLabel(props.row.kind)}</span>
          <Badge tone={STATE_TONE[props.row.state]}>{stateLabel(props.row.state)}</Badge>
          <Show when={props.row.isDefault}>
            <Badge tone="primary" icon="check">{pt("default.mark")}</Badge>
            <Show when={props.view.savedDefault === props.row.id}>
              <span class="text-xs text-muted">{pt("default.yours")}</span>
            </Show>
          </Show>
        </div>
        <p class={PV_DETAIL} data-pv="detail">{props.row.detail}</p>
        <Show when={models()}>
          {(m) => <p class={PV_LINE} data-pv="models"><b>{pt("models")}</b> {m()}</p>}
        </Show>
        <Show when={reasonLine(props.row)}>
          {(r) => <p class={PV_LINE} data-pv="reason">{r()}</p>}
        </Show>
        <Show when={props.row.key}>
          {(key) => (
            <ProviderKey
              provider={props.row.id}
              label={props.row.label}
              keyStatus={key()}
              locked={props.row.problem === "key-locked"}
              busy={props.busy}
              error={props.keyError}
              done={props.keyDone}
              onSetKey={props.onSetKey}
              onUnlocked={props.onUnlocked}
            />
          )}
        </Show>
      </div>
      <Show when={offersMakeDefault(props.view, props.row)}>
        <Button
          disabled={props.busy !== null || props.view.forcedBy !== null}
          aria-describedby={props.forcedNote}
          aria-label={pt("default.makeLabel", { provider: props.row.label })}
          data-make-default={props.row.id}
          onPress={() => { props.onMakeDefault(props.row.id); }}
        >
          {saving() ? pt("default.making") : pt("default.make")}
        </Button>
      </Show>
    </li>
  );
}
