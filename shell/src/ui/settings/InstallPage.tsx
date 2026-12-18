// Settings › Marketplace › Install from a file, `/settings/marketplace/install/file?ws=<ws>`
// (mockup marketplace-install-file): the back link and breadcrumb, then the plan being read, the
// install view (InstallView), or why the folder or zip was refused, each refusal in a sentence,
// with "Choose another folder or zip…". The address names no plan (its id is never in a URL): a
// page opened afresh has none, and offers to pick one.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Switch, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { workspaces } from "../../state/client";
import { refusalText } from "../../state/installStrings";
import { forgetInstall, installState } from "../../state/pluginInstall";
import { followLink, marketplaceHref, settingsHref } from "../../state/router";
import { DEFAULT_PAGE } from "../../state/settingsCategories";
import { ButtonLink, Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE } from "../look";
import { SETTINGS_MAIN } from "./look";
import { MK_EMPTY, MK_EMPTY_ACTS } from "./marketLook";
import { IF_ACTS, IF_ERR, IF_ERR_ICON, IF_PATH } from "./installLook";
import { InstallPicker } from "./InstallPicker";
import { InstallView } from "./InstallView";
import { MP_CRUMB_HERE, MP_CRUMB_LINK, MP_CRUMB_NEXT, MP_CRUMBS, MP_NAV } from "./storeLook";
import { ins, insAround } from "./installStrings";

const workspaceName = (slug: string) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug;

export function InstallPage(props: { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const marketHref = () => marketplaceHref(slug());
  // Leaving the view drops the plan shown; the server drops its package when it expires.
  onCleanup(forgetInstall);

  const refused = () => {
    const s = installState();
    return s.status === "refused" ? s : null;
  };
  const ready = () => {
    const s = installState();
    return s.status === "ready" ? s : null;
  };
  const planning = () => {
    const s = installState();
    return s.status === "planning" ? s : null;
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="marketplace-install" data-install-state={installState().status}>
      <div class={MP_NAV}>
        <a class={TOOL_LINK} href={marketHref()} data-action="back-to-marketplace" onClick={(e) => { followLink(e, marketHref()); }}>
          ‹ Marketplace
        </a>
        <nav aria-label={ins("page.crumbs")}>
          <ol class={MP_CRUMBS}>
            <li><a class={MP_CRUMB_LINK} href={settingsHref(DEFAULT_PAGE, slug())} onClick={(e) => { followLink(e, settingsHref(DEFAULT_PAGE, slug())); }}>{ins("page.settings")}</a></li>
            <li class={MP_CRUMB_NEXT}><a class={MP_CRUMB_LINK} href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>{ins("page.marketplace")}</a></li>
            <li class={MP_CRUMB_NEXT}><span class={MP_CRUMB_HERE} aria-current="page">{ins("page.here")}</span></li>
          </ol>
        </nav>
      </div>

      <Switch>
        <Match when={planning()}>
          {(s) => {
            const [before, after] = insAround("page.reading", "path");
            return <output class={LOADING_LINE}>{before}<span class={IF_PATH}>{s().path}</span>{after}</output>;
          }}
        </Match>
        <Match when={ready()}>
          {(s) => <InstallView result={s().result} path={s().path} picked={s().picked} readAt={s().readAt} snapshot={props.snapshot} />}
        </Match>
        <Match when={refused()}>
          {(s) => (
            <section class={IF_ERR} role="alert" aria-labelledby="if-err-h" data-refusal={s().refusal?.reason ?? "error"}>
              <Glyph name="triangle-alert" class={IF_ERR_ICON} />
              <h2 id="if-err-h">
                {(() => {
                  const r = s().refusal;
                  return r ? refusalText(r, { picked: s().picked, nameOf: (id) => id, workspaceName }) : ins("page.readFailed", { picked: s().picked, message: s().message });
                })()}
              </h2>
              <p class="text-sm">{ins("page.nothingInstalled")}</p>
              <p class="text-xs text-muted"><span class={IF_PATH}>{s().path}</span></p>
              <div class={IF_ACTS}>
                <ButtonLink size="large" href={marketHref()} onPress={(e) => { followLink(e, marketHref()); }}>{ins("page.back")}</ButtonLink>
                <InstallPicker workspace={slug()} tone="primary" size="large" label={ins("page.another")} />
                <InvestigateError
                  surface="install"
                  area="Install from a file"
                  message={(() => {
                    const r = s().refusal;
                    return r ? refusalText(r, { picked: s().picked, nameOf: (id) => id, workspaceName }) : ins("page.readFailed", { picked: s().picked, message: s().message });
                  })()}
                  details={{ Path: s().path, ...(s().refusal ? { Refusal: s().refusal?.reason ?? "" } : {}) }}
                />
              </div>
            </section>
          )}
        </Match>
        <Match when={true}>
          <section class={MK_EMPTY} aria-labelledby="if-none-h" data-empty="install">
            <h2 id="if-none-h">{ins("page.noneTitle")}</h2>
            <p class="text-sm text-muted">{ins("page.noneBody")}</p>
            <div class={MK_EMPTY_ACTS}>
              <InstallPicker workspace={slug()} tone="primary" size="large" />
            </div>
          </section>
        </Match>
      </Switch>
    </div>
  );
}
