// Confirming a change of one workspace's plugins, from Settings › Marketplace and a store page.
// Add: asks `plugin.addPlan` first and shows what one Add would add (its missing requirements,
// then the plugin) and everything each is granted; Add then adds with exactly that plan. When the
// manifests moved since (`-32002` `changed`), it says so, asks for the plan again and shows the new
// one to confirm. Remove: says what goes, then removes; a refusal (another added plugin requires
// it) is said in the dialog, by name.
//
// Mounted when the person presses Add or Remove; opens as a modal `<dialog>`; `onClose` runs once
// it closes (Cancel, Escape, or the change done).
//
// An add-plugin card (`onConfirmPlan`) shows the same plan, but Add hands it back and closes: the
// card answers with it, and says there whatever that answer meets.

import type { AddPlan } from "@bindings/AddPlan";
import { SCROLL_FOCUS } from "../lib/scrollFocus";
import { For, Match, Show, Switch, createSignal, onMount, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { isPlanChanged } from "../../api/errorData";
import { mx } from "../../state/marketStrings";
import { changeErrorText, listWords, type ChangeContext } from "../../state/pluginAdmin";
import { useWorkspace } from "../../state/client";
import { addPlugin, planAdd, removePlugin } from "../../state/plugins";
import { declinedOfPlan, planDeclining, toggled, type Declined } from "../../state/requests";
import { backendOf, programFlagsOf } from "../../state/sandboxLines";
import { hostFlagsOf } from "../../state/hostLines";
import { folderOf, liveUnusable, unusableList } from "../../state/unusable";
import { GrantList } from "../plugins/GrantList";
import { Button, Dialog, DialogFooter } from "../lib";
import { BADGE_NON } from "./look";
import { PLUG_BODY, PLUG_DIALOG, PLUG_DIALOG_ADD, PLUG_PLAN } from "./marketLook";
import { LOADING_LINE } from "../look";

export interface PluginChange {
  mode: "add" | "remove";
  workspace: string;
  workspaceName: string;
  plugin: string;
  name: string;
  /** A plugin's name from its id, for the sentences naming other plugins. */
  nameOf: (id: string) => string;
}

type Plan = { status: "loading" } | { status: "ready"; plan: AddPlan } | { status: "error"; message: string };

export function PluginChangeDialog(props: {
  change: PluginChange;
  onClose: () => void;
  /** Add hands the plan shown to the caller instead of adding it (an add-plugin card's answer). */
  onConfirmPlan?: (plan: AddPlan) => void;
}) {
  // The change is fixed for the dialog's life: it is mounted again for another one.
  const change = untrack(() => props.change);
  const handOver = untrack(() => props.onConfirmPlan);
  const ctx = (action: ChangeContext["action"]): ChangeContext => ({
    action,
    plugin: change.plugin,
    workspaceName: change.workspaceName,
    nameOf: change.nameOf,
  });
  // The plan's `unusableHere` is read once, when the dialog opens: a folder set since clears its
  // `noFolder` entries (nothing is added: the core is the only judge).
  const wsTopic = useWorkspace(() => change.workspace);
  const folder = () => folderOf(wsTopic().data);
  const [plan, setPlan] = createSignal<Plan>({ status: "loading" });
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  // Set when Add was refused as `changed`: the plan shown now is the new one.
  const [changed, setChanged] = createSignal<string | null>(null);

  // The requested items left unticked, by plugin: the optional ones at first. What stays unticked is not granted.
  const [declined, setDeclined] = createSignal<Declined>({});
  const toggleFor = (id: string) => (item: string, ticked: boolean) => {
    setDeclined({ ...declined(), [id]: toggled(declined()[id] ?? [], item, ticked) });
  };

  const loadPlan = () => {
    setPlan({ status: "loading" });
    planAdd(change.workspace, change.plugin).then(
      (p) => { setDeclined(declinedOfPlan(p)); setPlan({ status: "ready", plan: p }); },
      (err: unknown) => setPlan({ status: "error", message: changeErrorText(err, ctx("plan")) }),
    );
  };

  onMount(() => {
    if (change.mode === "add") loadPlan();
  });

  const close = () => { props.onClose(); };
  const ready = () => {
    const p = plan();
    return p.status === "ready" ? p.plan : null;
  };
  const requirements = () => ready()?.plugins.filter((x) => x.id !== change.plugin) ?? [];
  const confirm = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      if (change.mode === "add") {
        const plan = ready();
        if (plan === null) return;
        const shown = planDeclining(plan, declined());
        setChanged(null);
        if (handOver) handOver(shown);
        else await addPlugin(change.workspace, change.plugin, shown);
      } else {
        await removePlugin(change.workspace, change.plugin);
      }
      close();
    } catch (err) {
      if (change.mode === "add" && isPlanChanged(err)) {
        setChanged(changeErrorText(err, ctx("add")));
        loadPlan();
      } else {
        setError(changeErrorText(err, ctx(change.mode)));
      }
    } finally {
      setBusy(false);
    }
  };
  const canConfirm = () => !busy() && (change.mode === "remove" || ready() !== null);
  const named = { name: change.name, workspace: change.workspaceName };
  const title = () => mx(change.mode === "add" ? "change.addTitle" : "change.removeTitle", named);

  return (
    <Dialog
      open
      title={title()}
      size="wide"
      aria-describedby="pc-d"
      data-dialog={`plugin-${change.mode}`}
      data-plugin={change.plugin}
      onClose={() => { if (!busy()) close(); }}
      class={change.mode === "add" ? PLUG_DIALOG_ADD : PLUG_DIALOG}
    >
      {/* Only this scrolls: the title above and the buttons under stay put. A Tab stop, so the
          keyboard scrolls it even when it holds no control (a removal, a plan with nothing to tick). */}
      <div class={PLUG_BODY} data-part="plan-body" role="region" aria-label={title()} {...SCROLL_FOCUS}>
      <Show when={changed()}>{(m) => <p class="text-xs text-bad-text" role="alert" data-plan-changed="true">{m()}</p>}</Show>

      <Switch>
        <Match when={change.mode === "remove"}>
          <p id="pc-d" class="text-sm">{mx("change.removeBody", named)}</p>
        </Match>
        <Match when={plan().status === "loading"}>
          <output id="pc-d" class={LOADING_LINE}>{mx("change.reading", named)}</output>
        </Match>
        <Match when={(() => { const p = plan(); return p.status === "error" ? p.message : null; })()}>
          {(message) => (
            <div class="flex flex-col gap-3">
              <p id="pc-d" class="text-xs text-bad-text" role="alert">{message()}</p>
              <div class="flex items-center gap-2">
                <Button data-action="retry-plan" onPress={loadPlan}>{mx("change.retry")}</Button>
                <InvestigateError surface="settings" area={`Plugin ${change.mode} dialog: plan`} message={message()} plugin={change.plugin} />
              </div>
            </div>
          )}
        </Match>
        <Match when={ready()}>
          {(shown) => (
            <>
              <p id="pc-d" class="text-sm">
                {mx("change.addBody", named)}
                <Show when={requirements().length > 0}>
                  {mx("change.requires", { plugins: listWords(requirements().map((r) => r.name)) })}
                </Show>
              </p>
              <div class={PLUG_PLAN} data-plan={shown().plugins.map((p) => p.id).join(" ")}>
                <For each={shown().plugins}>
                  {(p) => (
                    <GrantList
                      plugin={p.id}
                      name={p.name}
                      permissions={p.permissions}
                      unusable={liveUnusable(unusableList(p.unusableHere), folder())}
                      workspace={change.workspace}
                      backend={backendOf(p.backend)}
                      ui={p.ui}
                      programFlags={programFlagsOf(p.programFlags)}
                      hostFlags={hostFlagsOf(p.hostFlags)}
                      requests={p.requests}
                      tools={p.tools}
                      declined={declined()[p.id] ?? []}
                      onToggle={toggleFor(p.id)}
                      title={
                        <>
                          {p.name} <span class={BADGE_NON}>{p.version}</span>
                          <Show when={p.id !== change.plugin}> <span class="text-xs text-muted">{mx("change.addedWith")}</span></Show>
                        </>
                      }
                    />
                  )}
                </For>
              </div>
            </>
          )}
        </Match>
      </Switch>
      </div>

      {/* Out of the scrolled body, so a refusal shows beside the buttons whatever the plan's length. */}
      <Show when={error()}>{(m) => <><p class="text-xs text-bad-text" role="alert" data-change-error="true">{m()}</p><InvestigateError surface="settings" area={`Plugin ${change.mode} dialog`} message={m()} plugin={change.plugin} /></>}</Show>

      <DialogFooter>
        <Button size="large" emphasis="low" autofocus={change.mode === "remove"} disabled={busy()} onPress={close}>
          {mx("change.cancel")}
        </Button>
        <Button
          size="large"
          tone={change.mode === "remove" ? "danger" : "primary"}
          disabled={!canConfirm()}
          data-action={change.mode === "add" ? "confirm-add" : "confirm-remove"}
          onPress={() => void confirm()}
        >
          {change.mode === "add" ? mx("change.add", named) : mx("change.remove")}
        </Button>
      </DialogFooter>
    </Dialog>
  );
}
