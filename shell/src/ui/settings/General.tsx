// Settings › General (`/settings/general`): Papote itself, its version and how it updates (wiki:
// Updates and distribution › Where it shows; mockup settings-general). Instance-wide like
// Marketplace: the workspace only picks the frame around the page. While Updates is off (Settings ›
// Experimental) the Papote card and Advanced give way to one line linking there. New workspaces,
// Auto title and Automations (`general.get` / `general.set`) close the page whatever that flag says.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show } from "solid-js";
import { connection } from "../../state/client";
import { updatesOn } from "../../state/experimental";
import { xp } from "../../state/experimentalStrings";
import { updates } from "../../state/updateClient";
import { AutoTitle } from "./AutoTitle";
import { AutomationLimits } from "./AutomationLimits";
import { ExperimentalNote } from "./ExperimentalNote";
import { GeneralAdvanced } from "./GeneralAdvanced";
import { LogSettings } from "./LogSettings";
import { BADGE_NON, PAGE_HEAD, PAGE_TITLE, SETTINGS_MAIN } from "./look";
import { NewWorkspaces } from "./NewWorkspaces";
import { PapoteCard } from "./PapoteCard";
import { gs } from "./generalStrings";

export function General(props: { snapshot: WorkspaceSnapshot }) {
  return (
    <div class={SETTINGS_MAIN} data-settings-page="general">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{gs("page.title")}</h1>
          <span class={BADGE_NON} title={gs("page.scopeTitle")}>{gs("page.scope")}</span>
        </div>
        <p>{gs("page.intro")}</p>
      </div>
      {/* Updates off (Settings › Experimental): the card and Advanced are gone, one line in their place. */}
      <Show when={updatesOn()} fallback={<UpdatesOffNote workspace={props.snapshot.workspace.slug} />}>
        <PapoteCard />
      </Show>
      <LogSettings />
      <Show when={updatesOn()}>
        <GeneralAdvanced workspace={props.snapshot.workspace.slug} />
      </Show>
      {/* Not tied to the Updates flag. */}
      <NewWorkspaces />
      <AutoTitle />
      <AutomationLimits />
    </div>
  );
}

/** "Papote 0.2.0 · stable channel. Updates are an experimental feature…", the version when known. */
function UpdatesOffNote(props: { workspace: string }) {
  // The app's status when it was read while Updates was on; else the server's version, as `hello` gave it.
  const version = () => {
    const status = updates.state.status;
    if (status !== null) return xp("off.version", { version: status.version, channel: status.channel });
    const s = connection.status();
    return s.kind === "ready" ? xp("off.versionOnly", { version: s.server.server }) : null;
  };
  const text = () => {
    const v = version();
    return v === null ? xp("off.updates") : xp("off.updatesVersion", { version: v });
  };
  return <ExperimentalNote text={text()} workspace={props.workspace} flag="updates" />;
}
