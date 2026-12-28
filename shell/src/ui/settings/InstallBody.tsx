// What an install view shows under its header, whether the package came from a file (InstallView)
// or from a source (SourceInstallView): what blocks it and what it notes, the permissions, powers,
// dependencies and what it adds, and the Details column each of them owns (`aside`).

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { JSX } from "solid-js";
import { InstallPermissions, InstallPowers, InstallProblems, PlanNotes } from "./InstallSections";
import { AddsSection, DependenciesSection } from "./StoreSections";
import { MP_COLS, MP_MAIN } from "./storeLook";

export function InstallBody(props: { details: PluginDetails; plan: InstallPlan; workspace: string; workspaceName: string; aside: JSX.Element }) {
  return (
    <>
      <InstallProblems plan={props.plan} />
      <PlanNotes plan={props.plan} />

      <div class={MP_COLS}>
        <div class={MP_MAIN}>
          <InstallPermissions details={props.details} plan={props.plan} />
          <InstallPowers plan={props.plan} />
          <DependenciesSection details={props.details} workspace={props.workspace} workspaceName={props.workspaceName} />
          <AddsSection details={props.details} workspace={props.workspace} workspaceName={props.workspaceName} />
        </div>
        {props.aside}
      </div>
    </>
  );
}
