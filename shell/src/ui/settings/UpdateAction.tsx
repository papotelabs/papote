// **Update** on a plugin's card or store page (wiki: Updates and distribution › Updates and the
// policy; mockup settings-marketplace's cards): shown while its own source offers a newer version
// (`plugin.updates`). Pressed, it downloads the offered version (`plugin.sourcePlan`, the button
// saying "Downloading…") and opens the shared confirmation (InstallFlow) with what the update asks
// beside the version it replaces; the toast after it offers Undo. An offer whose plan adds a
// permission reads **Review update**: the same steps, never part of Update all. A refusal is a
// toast whose Details opens the install view of that source, which says why and offers Try again.

import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { UpdateOffer } from "@bindings/UpdateOffer";
import { Show, createSignal } from "solid-js";
import { needsReview, offerFor } from "../../state/pluginUpdates";
import { reviewedOf } from "../../state/remotePlugins";
import { navigate, sourceInstallHref } from "../../state/router";
import { toasts } from "../../state/toasts";
import { failureText, planUpdate, updateBatch } from "../../state/updateRun";
import { ux } from "../../state/pluginUpdateStrings";
import { Button } from "../lib";
import { InstallFlow } from "./InstallFlow";

/** The owner of an update's refusal toasts; each plugin's replaces its last. */
const OWNER = {};

export function UpdateAction(props: { plugin: string; name: string; workspace: { slug: string; name: string }; size?: "large" }) {
  const offer = () => offerFor(props.plugin);
  const [busy, setBusy] = createSignal(false);
  const [plan, setPlan] = createSignal<PluginSourcePlanResult | null>(null);

  const press = async (o: UpdateOffer) => {
    if (busy()) return;
    setBusy(true);
    try {
      setPlan(await planUpdate(o));
    } catch (error: unknown) {
      const href = sourceInstallHref({ source: o.source, plugin: o.plugin }, props.workspace.slug);
      toasts.pushView(
        OWNER,
        o.plugin,
        props.name,
        { text: ux("card.failed", { name: props.name, message: failureText(error, props.name) }), tone: "danger", action: { label: ux("card.details") } },
        () => { navigate(href); },
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Show when={offer()}>
        {(o) => {
          const review = () => needsReview(o());
          const names = () => ({ name: props.name, version: o().offered });
          /** A store page is the plugin’s own: its visible words say it all. A card names the plugin. */
          const label = () => {
            if (props.size === "large") return undefined;
            return ux(review() ? "card.reviewLabel" : "card.updateLabel", names());
          };
          const text = () => {
            if (busy()) return ux("card.downloading");
            if (review()) return ux("card.review");
            return props.size === "large" ? ux("card.updateTo", { version: o().offered }) : ux("card.update");
          };
          return (
            <Button
              size={props.size}
              tone="primary"
              disabled={busy() || updateBatch.phase !== "idle"}
              aria-busy={busy() ? "true" : undefined}
              aria-haspopup="dialog"
              aria-label={label()}
              title={review() ? ux("card.reviewTitle", { from: o().installed }) : undefined}
              data-action={review() ? "review-update" : "update-plugin"}
              data-offered={o().offered}
              onPress={() => void press(o())}
            >
              {text()}
            </Button>
          );
        }}
      </Show>
      {/* Outside the offer's Show: the offer goes once installed, before the dialog has finished. */}
      <Show when={plan()}>
        {(p) => (
          <InstallFlow
            confirm={{
              planId: p().planId,
              plan: p().plan,
              from: { kind: "source", source: p().source, replacesOrigin: p().replacesOrigin },
              permissions: p().details.permissions,
              publisher: p().details.publisher?.name ?? null,
              reviewed: reviewedOf(p().plan.plugin, p().source.id),
              workspace: props.workspace,
            }}
            onExpired={() => setPlan(null)}
            onCancel={() => setPlan(null)}
            onFinished={() => setPlan(null)}
          />
        )}
      </Show>
    </>
  );
}
