// Confirming an install, from a folder or a zip (mockup marketplace-install-file's #ins-confirm) or
// from a saved source (marketplace-install-source's #is-confirm): one confirmation for both (row
// 203 D14). A file's says "No publisher vouches for this plugin: it was not signed."; a source's,
// "Signed by <source>'s key (4f9a…c21e)", the publisher its signed record names (never the
// package's own claim: "not verified" when it names none), the mark when that record says Papote
// reviewed it (`PlanSource`), and the badge it installs with. Then what the install
// does, and for a new install what adding it to the workspace asks for.
//
// Install sends `plugin.install` with the plan shown. **Install and add to <workspace>** (D6,
// offered for a new install) then adds it at once when the add asks nothing new
// (state/installAdd.ts), else hands over to the Add dialog (`onDone` with `ask`). A refusal is said
// in the dialog; an expired plan closes it for the view to say so.
//
// An add-plugin card of a plugin not installed yet (`forCard`) shows one button, Install and add:
// it installs, then leaves the add to the card, which answers with the plan; a refusal closes the
// dialog for the card to say it, with Try again.

import type { InstallOrigin } from "@bindings/InstallOrigin";
import type { InstallPlan } from "@bindings/InstallPlan";
import type { PlanSource } from "@bindings/PlanSource";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { For, Match, Show, Switch, createSignal, untrack } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { installRefusalOf } from "../../api/installErrorData";
import { messageOf, workspaces } from "../../state/client";
import { addAfterInstall, type AddOutcome } from "../../state/installAdd";
import { PAPOTE_BADGE } from "../../state/marketRemote";
import { installActionLabel, refusalText, type Picked } from "../../state/installStrings";
import { installPlan } from "../../state/pluginInstall";
import { fingerprintEnds, six, sixAround } from "../../state/sourceInstallStrings";
import { permissionRows } from "../../state/storePage";
import { Button, Dialog, DialogFooter, Glyph } from "../lib";
import { BADGE_FILE, IF_SIGNED, IF_UNSIGNED, IS_FP } from "./installLook";
import { BADGE_ACCENT, BADGE_CUSTOM } from "./marketLook";
import { ReviewedMark } from "./ReviewedMark";
import { UpdateDiffLines } from "./UpdateDiffLines";
import { ins, insAround } from "./installStrings";

/** Where the package came from, as the confirmation vouches for it. */
export type InstallFrom =
  | { kind: "file"; picked: Picked }
  | { kind: "source"; source: PlanSource; replacesOrigin: InstallOrigin | null };

export interface InstallConfirm {
  planId: string;
  plan: InstallPlan;
  from: InstallFrom;
  /** What the package asks for (its store page's), as adding it would grant it. */
  permissions: PluginPermissions;
  /** The workspace of the page, for **Install and add to <workspace>**. */
  workspace: { slug: string; name: string };
}

const workspaceName = (slug: string) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;

export function InstallConfirmDialog(props: {
  confirm: InstallConfirm;
  /** Installed; `add` is how adding went when Install and add was pressed, else null. */
  onDone: (result: PluginInstallResult, add: AddOutcome | null) => void;
  /** The server said the plan expired: the view says so. */
  onExpired: () => void;
  onClose: () => void;
  /** Set for an add-plugin card's install: the add is the card's, and a failure is said there. */
  forCard?: { onFailed: (message: string) => void };
}) {
  // Fixed for the dialog's life: a new plan mounts it again.
  const c = untrack(() => props.confirm);
  const label = installActionLabel(c.plan.kind, c.plan.version);
  const isNew = c.plan.kind === "new";
  const asks = permissionRows(c.permissions);
  const source = c.from.kind === "source" ? c.from : null;
  const forCard = untrack(() => props.forCard);
  const asksAround = sixAround("confirm.asks", "list", { workspace: c.workspace.name });
  const signed = (name: string) => sixAround("confirm.signed", "fingerprint", { source: name });
  const [busy, setBusy] = createSignal<"install" | "add" | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  const confirm = async (add: boolean) => {
    if (busy() !== null) return;
    setBusy(add ? "add" : "install");
    setError(null);
    let result: PluginInstallResult;
    try {
      result = await installPlan(c.planId);
    } catch (err: unknown) {
      setBusy(null);
      const refusal = installRefusalOf(err);
      if (refusal?.reason === "plan-expired") {
        props.onExpired();
        props.onClose();
        return;
      }
      const picked = c.from.kind === "file" ? c.from.picked : null;
      const sourceName = (id: string) => (source !== null && source.source.id === id ? source.source.name : id);
      const message = refusal ? refusalText(refusal, { picked, nameOf: () => c.plan.name, workspaceName, sourceName }) : messageOf(err);
      if (forCard) forCard.onFailed(message);
      else setError(message);
      return;
    }
    const outcome = add && !forCard ? await addAfterInstall(c.workspace.slug, result.plugin, c.permissions) : null;
    setBusy(null);
    props.onDone(result, outcome);
  };

  const named = { name: c.plan.name, version: c.plan.version };
  const title = () => {
    switch (c.plan.kind) {
      case "new": return ins("confirm.new", named);
      case "update": return ins("confirm.update", named);
      case "reinstall": return ins("confirm.reinstall", named);
      case "downgrade": return ins("confirm.downgrade", named);
    }
  };

  return (
    <Dialog open title={title()} class="text-start" aria-describedby="ic-vouch" data-dialog="plugin-install" data-plugin={c.plan.plugin} data-from={c.from.kind} onClose={() => { if (busy() === null) props.onClose(); }}>
      <Show
        when={source}
        fallback={<p class={IF_UNSIGNED} id="ic-vouch"><Glyph name="triangle-alert" /> {ins("confirm.unsigned")}</p>}
      >
        {(s) => (
          <p class={IF_SIGNED} id="ic-vouch" data-part="signed">
            <Glyph name="shield-check" />
            <span>
              {signed(s().source.name)[0]}
              <span class={IS_FP} title={s().source.keyFingerprint}>{fingerprintEnds(s().source.keyFingerprint)}</span>
              {signed(s().source.name)[1]}
            </span>
          </p>
        )}
      </Show>
      <Show when={source}>
        {(s) => (
          <p class="m-0 flex flex-wrap items-center gap-2 text-sm" data-part="publisher">
            <Show when={s().source.publisher?.trim()} fallback={<span>{six("publisher.unverified", { source: s().source.name })}</span>}>
              {(p) => <span>{ins("view.by", { publisher: p() })}</span>}
            </Show>
            <Show when={s().source.reviewed}><ReviewedMark /></Show>
          </p>
        )}
      </Show>
      <ul class="m-0 flex list-disc flex-col gap-1 ps-5 text-sm">
        <Switch>
          <Match when={source}>
            {(s) => (
              <>
                <Show when={s().source.badge} fallback={<li>{six("confirm.noBadge", { source: s().source.name })}</li>}>
                  {(b) => {
                    const [before, after] = sixAround("confirm.badge", "badge", { source: s().source.name });
                    return <li data-part="badge">{before}<span class={b() === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM}>{b()}</span>{after}</li>;
                  }}
                </Show>
                <Show when={s().replacesOrigin?.kind === "file"}>
                  <li data-part="switch">{six("confirm.switch", { source: s().source.name })}</li>
                </Show>
              </>
            )}
          </Match>
          <Match when={c.from.kind === "file" ? c.from : null}>
            {(f) => {
              const [before, after] = insAround(f().picked === "zip" ? "confirm.copyZip" : "confirm.copyFolder", "badge");
              return <li>{before}<span class={BADGE_FILE}><Glyph name="file" /> {ins("view.fromFile")}</span>{after}</li>;
            }}
          </Match>
        </Switch>
        <Show when={c.plan.replaces}>
          {(r) => <li>{ins("confirm.kept", { version: r() })}</li>}
        </Show>
        <Show when={c.plan.replaces}>
          {(r) => <UpdateDiffLines diff={c.plan.permissions} replaces={r()} />}
        </Show>
        <Show when={c.plan.kind === "downgrade"}>
          <li>{ins("confirm.older", { version: c.plan.version, replaces: c.plan.replaces ?? "" })}</li>
        </Show>
        <Show
          when={isNew}
          fallback={<li>{ins("confirm.restarts")}</li>}
        >
          <li data-part="asks">
            <Show when={asks.length > 0} fallback={six("confirm.asksNothing", { workspace: c.workspace.name })}>
              {asksAround[0]}
              <For each={asks}>
                {(r, i) => (
                  <>
                    {i() > 0 ? "; " : ""}
                    {r.title.toLowerCase()} <span class="font-mono text-xs">{r.values.join(", ")}</span>
                  </>
                )}
              </For>
              {asksAround[1]}
            </Show>
          </li>
        </Show>
        <Show when={c.plan.shadowedByLocal}>
          <li>{ins("confirm.shadowed")}</li>
        </Show>
      </ul>
      <Show when={isNew && !forCard}>
        <p class="m-0 text-xs text-muted" data-part="add-note">{six("confirm.addNote", { workspace: c.workspace.name })}</p>
      </Show>
      <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert" data-install-error="true">{m()}</p><InvestigateError surface="install" area="Install confirmation" message={m()} plugin={c.plan.plugin} details={{ Version: c.plan.version, From: c.from.kind, Workspace: c.workspace.name }} /></>}</Show>
      <DialogFooter>
        <Button size="large" emphasis="low" disabled={busy() !== null} onPress={() => { props.onClose(); }}>{six("confirm.cancel")}</Button>
        <Show
          when={!forCard}
          fallback={
            <Button size="large" tone="primary" disabled={busy() !== null} data-action="confirm-install-add" onPress={() => void confirm(true)}>
              {isNew ? six("confirm.installAndAdd", { workspace: c.workspace.name }) : label}
            </Button>
          }
        >
          <Button
            size="large"
            tone={isNew ? undefined : "primary"}
            disabled={busy() !== null}
            data-action="confirm-install"
            onPress={() => void confirm(false)}
          >
            {label}
          </Button>
        </Show>
        <Show when={isNew && !forCard}>
          <Button size="large" tone="primary" disabled={busy() !== null} data-action="confirm-install-add" onPress={() => void confirm(true)}>
            {six("confirm.installAndAdd", { workspace: c.workspace.name })}
          </Button>
        </Show>
      </DialogFooter>
    </Dialog>
  );
}
