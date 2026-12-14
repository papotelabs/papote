// Settings › Papote › Updates (`/settings/papote/updates`): Papote's version and how it updates
// (wiki: Updates and distribution › Where it shows; mockup settings-general). Instance-wide: the
// workspace only picks the frame around the page. While Updates is off (Experimental › Features)
// the Papote card and Advanced give way to one line linking there.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show } from "solid-js";
import { connection } from "../../state/client";
import { updatesOn } from "../../state/experimental";
import { xp } from "../../state/experimentalStrings";
import { updates } from "../../state/updateClient";
import { ExperimentalNote } from "./ExperimentalNote";
import { GeneralAdvanced } from "./GeneralAdvanced";
import { SETTINGS_MAIN } from "./look";
import { PapoteCard } from "./PapoteCard";
import { gs } from "./generalStrings";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";

export function Updates(props: { snapshot: WorkspaceSnapshot }) {
  return (
    <div class={SETTINGS_MAIN} data-settings-page="updates">
      <SettingsHead title={pageLabel("papote/updates")} scope="all" scopeTitle={gs("page.scopeTitle")} lead={sv("lead.papote/updates")} />
      {/* Updates off (Experimental › Features): the card and Advanced are gone, one line in their place. */}
      <Show when={updatesOn()} fallback={<UpdatesOffNote workspace={props.snapshot.workspace.slug} />}>
        <PapoteCard />
        <GeneralAdvanced workspace={props.snapshot.workspace.slug} />
      </Show>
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
