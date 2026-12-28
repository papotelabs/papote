// Settings › Experimental › Features (`/settings/experimental/features`; mockups
// settings-experimental and settings/redo "Experimental (MCP servers off / on)"): the features that
// are not finished, Updates on unless turned off here, the others off until turned on, for the whole
// Papote on this computer. The flags are read and set through state/experimental.ts; a refused set
// leaves the switch as it was and says why on its row. Instance-wide: the snapshot only picks the
// frame. The page is titled "Experimental features" whichever flags are on, with no crumb above
// (SettingsView.tsx) and no title on its one card, and a row keeps its height when its switch
// turns: nothing moves under the pointer.

import type { ExperimentalFlag } from "@bindings/ExperimentalFlag";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connectedAccountsOn, experimental, loadFlags, mcpServersOn, setFlag } from "../../state/experimental";
import { aroundLink, xp } from "../../state/experimentalStrings";
import { followLink, marketplaceHref, mcpHref, settingsHref } from "../../state/router";
import { ACCOUNTS_PAGE } from "../../state/settingsCategories";
import { TOOL_LINK } from "../dock/look";
import { Button, Glyph, SwitchControl } from "../lib";
import { LOADING_LINE, NMAIN, NMETA, NOTICE_BAD } from "../look";
import { CARD, SETROW, SETTINGS_MAIN, XP_LISTED, XP_NEEDS } from "./look";
import { MK_ROW_ERR } from "./marketLook";
import { SettingsHead } from "./SettingsHead";

export function Experimental(props: { snapshot: WorkspaceSnapshot }) {
  const marketHref = () => marketplaceHref(props.snapshot.workspace.slug);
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
  const mcpListHref = () => mcpHref(null, props.snapshot.workspace.slug);
  const accountsHref = () => settingsHref(ACCOUNTS_PAGE, props.snapshot.workspace.slug);
  return (
    <div class={SETTINGS_MAIN} data-settings-page="experimental">
      <SettingsHead title={xp("page.title")} scope="all" scopeTitle={xp("page.scopeTitle")} lead={xp("page.lede")} />

      {/* The page's one card: the title above names it, so it has a name for assistive software only. */}
      <section class={CARD} id="experimental-flags" aria-label={xp("list.title")} data-flags-load={experimental.load.status}>
        <Switch>
          <Match when={experimental.load.status === "loading"}>
            <output class={LOADING_LINE}>{xp("list.loading")}</output>
          </Match>
          <Match when={experimental.load.status === "error" ? experimental.load : false}>
            {(failed) => (
              <div class={NOTICE_BAD} role="alert" data-view-error="experimental">
                {xp("list.failed", { message: failed().message })}{" "}
                <Button emphasis="low" data-action="experimental-retry" onPress={() => void loadFlags()}>{xp("list.retry")}</Button>
                <InvestigateError surface="settings" area="Experimental" message={xp("list.failed", { message: failed().message })} />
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
              />
              <FlagRow
                flag="experimentalPlugins"
                id="xp-plugins"
                label={xp("experimentalPlugins.label")}
                hint={marketHint("experimentalPlugins.hint")}
              />
              <FlagRow
                flag="mcpServers"
                id="xp-mcp"
                label={xp("mcpServers.label")}
                hint={xp("mcpServers.hint")}
                more={<Listed on={mcpServersOn()} words="mcpServers" href={mcpListHref()} action="open-mcp-servers" />}
              />
              <FlagRow
                flag="connectedAccounts"
                id="xp-accounts"
                label={xp("connectedAccounts.label")}
                hint={xp("connectedAccounts.hint")}
                more={<Listed on={connectedAccountsOn()} words="connectedAccounts" href={accountsHref()} action="open-connected-accounts" />}
              />
              <FlagRow flag="remoteBackend" id="xp-backend" label={xp("remoteBackend.label")} hint={xp("remoteBackend.hint")} />
            </div>
          </Match>
        </Switch>
      </section>
    </div>
  );
}

/**
 * Where a flag's page is in the side list: "Now in the list: Experimental › MCP servers" with its
 * link while the flag is on, "Listed when on: …" in plain words while it is off. Both sentences are
 * laid out in one cell and the other is hidden, so the row is as tall either way; the link is
 * drawn only while on, so a hidden one is never reached by Tab nor read out.
 */
function Listed(props: { on: boolean; words: "mcpServers" | "connectedAccounts"; href: string; action: string }) {
  const now = () => aroundLink(xp(`${props.words}.now`));
  const later = () => aroundLink(xp(`${props.words}.later`));
  const place = () => xp(`${props.words}.link`);
  return (
    <span class={XP_LISTED} data-part="flag-more">
      <span data-shown={props.on}>
        {now().before}
        <Show when={props.on} fallback={place()}>
          <a class={TOOL_LINK} href={props.href} data-action={props.action} onClick={(e) => { followLink(e, props.href); }}>
            {place()}
          </a>
        </Show>
        {now().after}
      </span>
      <span data-shown={!props.on}>{later().before}{place()}{later().after}</span>
    </span>
  );
}

/** One flag: its name, what it does, what else it needs or opens, and its switch; a refused set under it. */
function FlagRow(props: { flag: ExperimentalFlag; id: string; label: string; hint: JSX.Element; needs?: string; more?: JSX.Element }) {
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
        {props.more}
        <Show when={error()}>
          {(message) => (
            <span class={MK_ROW_ERR} id={`${props.id}-error`} role="alert" data-part="flag-error">
              {xp(on() ? "set.failedOff" : "set.failedOn", { name: props.label, message: message() })}
            </span>
          )}
        </Show>
        <Show when={error()}>
          {(message) => <InvestigateError surface="settings" area="Experimental" message={xp(on() ? "set.failedOff" : "set.failedOn", { name: props.label, message: message() })} details={{ Flag: props.id }} />}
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
