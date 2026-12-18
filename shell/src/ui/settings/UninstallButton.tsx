// Uninstall… on an installed plugin's store page (wiki: Installing from a folder or a zip;
// `plugin.uninstall`): removes every version of it from Papote's plugins folder, after a
// confirmation. While a workspace still has it added, the server refuses (`in-use`), so the
// button is off beforehand with a note naming those workspaces: the workspaces come from the `workspaces`
// topic (`WorkspaceEntry.plugins`), instance-wide and kept current.

import { Show, createMemo, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { installRefusalOf } from "../../api/installErrorData";
import { messageOf, workspaces } from "../../state/client";
import { refusalText } from "../../state/installStrings";
import { workspacesUsing } from "../../state/pluginPage";
import { listWords } from "../../state/pluginAdmin";
import { uninstallPlugin } from "../../state/pluginInstall";
import { marketplaceHref, navigate } from "../../state/router";
import { toasts } from "../../state/toasts";
import { Button, Dialog } from "../lib";
import { ins } from "./installStrings";
import { MP_BLOCKED } from "./storeLook";

const OWNER = {};
const workspaceName = (slug: string) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;

export function UninstallButton(props: { plugin: string; name: string; version: string; workspace: string }) {
  const addedIn = createMemo(() => workspacesUsing(workspaces.list, props.plugin).map((w) => w.slug));
  const blocked = () => addedIn().length > 0;
  const [asking, setAsking] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  const uninstall = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      const result = await uninstallPlugin(props.plugin);
      setAsking(false);
      const text = ins(result.warnings.length > 0 ? "uninstall.doneLeft" : "uninstall.done", { name: props.name });
      toasts.pushView(OWNER, props.plugin, props.name, { text, tone: "success" }, null);
      navigate(marketplaceHref(props.workspace));
    } catch (err: unknown) {
      const refusal = installRefusalOf(err);
      setError(refusal ? refusalText(refusal, { picked: null, nameOf: () => props.name, workspaceName }) : messageOf(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button
        size="large"
        emphasis="low"
        disabled={blocked() || workspaces.status !== "ready"}
        aria-describedby={blocked() ? "mp-uninstall-blocked" : undefined}
        data-action="uninstall-plugin"
        onPress={() => { setError(null); setAsking(true); }}
      >
        {ins("uninstall.button")}
      </Button>
      <Show when={blocked()}>
        <span id="mp-uninstall-blocked" class={`${MP_BLOCKED} text-xs text-muted`} data-uninstall-blocked={addedIn().join(" ")}>
          {ins("uninstall.blocked", { workspaces: listWords(addedIn().map(workspaceName)) })}
        </span>
      </Show>
      <Show when={asking()}>
        <Dialog open title={ins("uninstall.title", { name: props.name })} aria-describedby="un-d" data-dialog="plugin-uninstall" data-plugin={props.plugin} onClose={() => setAsking(false)}>
          <p id="un-d" class="m-0 text-sm">
            {ins("uninstall.text", { name: props.name, version: props.version })}
          </p>
          <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert" data-uninstall-error="true">{m()}</p><InvestigateError surface="install" area="Plugin page: uninstall" message={m()} plugin={props.plugin} /></>}</Show>
          <div class="flex items-center gap-2">
            <span class="flex-1" />
            <Button size="large" emphasis="low" autofocus onPress={() => setAsking(false)}>{ins("cancel")}</Button>
            <Button size="large" tone="danger" disabled={busy()} data-action="confirm-uninstall" onPress={() => void uninstall()}>
              {ins("uninstall.confirm")}
            </Button>
          </div>
        </Dialog>
      </Show>
    </>
  );
}
