// Settings › Experimental (`/settings/experimental`; mockup settings-experimental): the features
// that are not finished, Updates on unless turned off here, the others off until turned on, for the whole Papote on this computer. The
// flags are read and set through state/experimental.ts; a refused set leaves the switch as it was
// and says why on its row. Instance-wide: the snapshot only picks the frame.

import type { ExperimentalFlag } from "@bindings/ExperimentalFlag";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, type JSX } from "solid-js";
import { experimental, loadFlags, setFlag } from "../../state/experimental";
import { aroundLink, xp } from "../../state/experimentalStrings";
import { followLink, settingsHref } from "../../state/router";
import { TOOL_LINK } from "../dock/look";
import { Button, Glyph, SwitchControl } from "../lib";
import { LOADING_LINE, NMAIN, NMETA, NOTICE_BAD } from "../look";
import { BADGE_NON, CARD, PAGE_HEAD, PAGE_TITLE, SETROW, SETTINGS_MAIN, XP_NEEDS } from "./look";
import { MK_ROW_ERR } from "./marketLook";

export function Experimental(props: { snapshot: WorkspaceSnapshot }) {
  const marketHref = () => settingsHref("marketplace", props.snapshot.workspace.slug);
  const marketHint = (key: "remoteMarketplace.hint" | "experimentalPlugins.hint") => {
    const parts = aroundLink(xp(key));
    return (
      <>
        {parts.before}
        <a class={TOOL_LINK} href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>
          {xp("remoteMarketplace.link")}
        </a>
        {parts.after}
      </>
    );
  };
  return (
    <div class={SETTINGS_MAIN} data-settings-page="experimental">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{xp("page.title")}</h1>
          <span class={BADGE_NON} title={xp("page.scopeTitle")}>{xp("page.scope")}</span>
        </div>
        <p>{xp("page.lede")}</p>
      </div>

      <section class={CARD} id="experimental-flags" aria-labelledby="xp-h" data-flags-load={experimental.load.status}>
        <h2 id="xp-h">{xp("list.title")}</h2>
        <Switch>
          <Match when={experimental.load.status === "loading"}>
            <output class={LOADING_LINE}>{xp("list.loading")}</output>
          </Match>
          <Match when={experimental.load.status === "error" ? experimental.load : false}>
            {(failed) => (
              <div class={NOTICE_BAD} role="alert" data-view-error="experimental">
                {xp("list.failed", { message: failed().message })}{" "}
                <Button emphasis="low" data-action="experimental-retry" onPress={() => void loadFlags()}>{xp("list.retry")}</Button>
              </div>
            )}
          </Match>
          <Match when={true}>
            <div>
              <FlagRow flag="remoteMarketplace" id="xp-remote" label={xp("remoteMarketplace.label")} hint={marketHint("remoteMarketplace.hint")} />
              <FlagRow
                flag="updates"
                id="xp-updates"
                label={xp("updates.label")}
                hint={xp("updates.hint")}
                needs={xp("updates.needs")}
              />
              <FlagRow
                flag="experimentalPlugins"
                id="xp-plugins"
                label={xp("experimentalPlugins.label")}
                hint={marketHint("experimentalPlugins.hint")}
              />
            </div>
          </Match>
        </Switch>
      </section>
    </div>
  );
}

/** One flag: its name, what it does, what else it needs, and its switch; a refused set under it. */
function FlagRow(props: { flag: ExperimentalFlag; id: string; label: string; hint: JSX.Element; needs?: string }) {
  const on = () => experimental.flags[props.flag] === true;
  const error = () => experimental.errors[props.flag];
  const described = () => [`${props.id}-hint`, props.needs !== undefined ? `${props.id}-needs` : null, error() !== undefined ? `${props.id}-error` : null].filter((s) => s !== null).join(" ");
  return (
    <div class={SETROW} data-flag={props.flag}>
      <div class={NMAIN}>
        <b id={`${props.id}-label`}>{props.label}</b>
        <span class={NMETA} id={`${props.id}-hint`}>{props.hint}</span>
        <Show when={props.needs}>
          {(needs) => (
            <span class={XP_NEEDS} id={`${props.id}-needs`}>
              <Glyph name="package" /> {needs()}
            </span>
          )}
        </Show>
        <Show when={error()}>
          {(message) => (
            <span class={MK_ROW_ERR} id={`${props.id}-error`} role="alert" data-part="flag-error">
              {xp(on() ? "set.failedOff" : "set.failedOn", { name: props.label, message: message() })}
            </span>
          )}
        </Show>
      </div>
      <SwitchControl
        checked={on()}
        disabled={experimental.saving[props.flag] === true}
        labelHidden
        label={props.label}
        aria-describedby={described()}
        data-setting={props.flag}
        onChange={(enabled) => void setFlag(props.flag, enabled)}
      />
    </div>
  );
}
