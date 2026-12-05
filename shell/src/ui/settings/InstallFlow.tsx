// What follows **Install…** on an install view, a file's or a source's (row 203 D6 and D14): the
// confirmation (InstallConfirmDialog); once installed, the toast (state/installFlow.ts); and when
// Install and add found the add asks for more than the confirmation showed, the Add dialog
// (PluginChangeDialog) for that workspace, before `onFinished` lets the view move on.

import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import { Match, Switch, createSignal, untrack } from "solid-js";
import type { AddOutcome } from "../../state/installAdd";
import { afterInstall } from "../../state/installFlow";
import { InstallConfirmDialog, type InstallConfirm } from "./InstallConfirmDialog";
import { PluginChangeDialog } from "./PluginChangeDialog";

type Step = { kind: "confirm" } | { kind: "add"; result: PluginInstallResult };

export function InstallFlow(props: {
  confirm: InstallConfirm;
  /** "Open its page" on a new install's toast; left out: none. */
  openPage?: (plugin: string) => void;
  onExpired: () => void;
  /** Cancelled before anything was installed. */
  onCancel: () => void;
  /** Installed (and added, or the Add dialog closed). */
  onFinished: (result: PluginInstallResult) => void;
}) {
  const c = untrack(() => props.confirm);
  const [step, setStep] = createSignal<Step>({ kind: "confirm" });

  const installed = (result: PluginInstallResult, add: AddOutcome | null) => {
    const open = props.openPage;
    const openPage = open ? () => { open(result.plugin); } : undefined;
    afterInstall(result, c.plan.name, c.plan.replaces, { add: add ? { workspaceName: c.workspace.name, outcome: add } : null, openPage });
    if (add?.kind === "ask") setStep({ kind: "add", result });
    else props.onFinished(result);
  };

  return (
    <Switch>
      <Match when={step().kind === "confirm"}>
        <InstallConfirmDialog confirm={c} onDone={installed} onExpired={() => { props.onExpired(); }} onClose={() => { props.onCancel(); }} />
      </Match>
      <Match when={(() => { const s = step(); return s.kind === "add" ? s : null; })()}>
        {(s) => (
          <PluginChangeDialog
            change={{
              mode: "add",
              workspace: c.workspace.slug,
              workspaceName: c.workspace.name,
              plugin: s().result.plugin,
              name: c.plan.name,
              nameOf: (id) => (id === c.plan.plugin ? c.plan.name : id),
            }}
            onClose={() => { props.onFinished(s().result); }}
          />
        )}
      </Match>
    </Switch>
  );
}
