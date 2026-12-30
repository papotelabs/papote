// A plugin of Settings › Marketplace that only a saved source lists (mockup settings-marketplace:
// GitHub, Jira for Acme): logo (`plugin.remoteLogo`), name, publisher and the source's badge; a
// one-line description; category, version and source, with "needs Papote <range>" when the version
// does not fit; "Also in <source> <version>"; then "Not installed" and Add to <workspace>….
//
// The whole card and Add open the install view, `/settings/marketplace/install/<source>/<plugin>`,
// (SourceInstallPage), which downloads the package and offers Install and Install and add to the
// workspace in one confirmation (row 203 D6). A version that does not fit has Add off, with why.
// The mockup's "Add to a workspace… ▾" menu of every workspace is not drawn, as on a found card.

import { Show } from "solid-js";
import type { MarketItem } from "../../state/marketplace";
import type { RemoteFacts } from "../../state/marketRemote";
import { sourceName } from "../../state/marketRemote";
import { mx } from "../../state/marketStrings";
import { sourcesState } from "../../state/pluginSources";
import { useRemoteLogo } from "../../state/remotePlugins";
import { followLink, sourceInstallHref, storeHref } from "../../state/router";
import { Button, ButtonLink } from "../lib";
import { BADGE_OK } from "../look";
import { BADGE_NON } from "./look";
import { MK_ACTS2, MK_CARD, MK_DESC, MK_FOOT, MK_META, MK_STATE } from "./marketLook";
import { CardHead, cardClick } from "./MarketplaceCardHead";
import { AlsoLines, StateExtras } from "./RemoteLines";
import { SourceBadge } from "./SourceBadge";

export function MarketplaceRemoteCard(props: {
  item: MarketItem;
  remote: RemoteFacts;
  workspace: string;
  workspaceName: string;
  query: string | null;
}) {
  // Installed but not found here (the lists crossed): its store page, not an install.
  const pageHref = () =>
    props.remote.installed
      ? storeHref(props.item.id, props.workspace, props.query)
      : sourceInstallHref({ source: props.remote.source, plugin: props.item.id }, props.workspace);
  const logo = useRemoteLogo(() => ({ source: props.remote.source, plugin: props.item.id, version: props.remote.version, hasLogo: props.remote.hasLogo }));
  const logoSrc = () => { const l = logo(); return l.status === "ready" ? l.url : null; };
  const needs = () => (props.remote.papote !== null ? mx("card.needs", { range: props.remote.papote }) : mx("card.incompatible"));
  return (
    <article
      class={MK_CARD}
      aria-label={props.item.name}
      data-plugin={props.item.id}
      data-kind="remote"
      data-source={props.remote.source}
      data-compatible={props.remote.compatible ? "true" : "false"}
      onClick={(e) => { cardClick(e, pageHref()); }}
    >
      <CardHead
        plugin={props.item.id}
        name={props.item.name}
        publisher={props.item.publisher}
        href={pageHref()}
        action="open-install-view"
        logo={null}
        src={logoSrc()}
        icon={props.item.icon}
        mark={props.item.mark}
        reviewed={props.remote.reviewed}
      >
        <SourceBadge source={props.remote.source} />
      </CardHead>
      <p class={MK_DESC} title={props.item.description}>{props.item.description || mx("card.noDescription")}</p>
      <div class={MK_META}>
        <Show when={props.item.category}>{(c) => <span class={BADGE_NON} data-category={c()}>{c()}</span>}</Show>
        <span>
          {mx("card.version", { version: props.remote.version })} · {sourceName(props.remote.source, sourcesState.sources)}
        </span>
        <Show when={!props.remote.compatible}>
          <span class={BADGE_NON} data-part="incompatible" title={mx("card.needsTitle", { range: props.remote.papote ?? "?" })}>{needs()}</span>
        </Show>
      </div>
      <AlsoLines remote={props.remote} ownSource={null} />
      <div class={MK_FOOT}>
        <span class={MK_STATE} data-state={props.remote.installed ? "installed" : "not-installed"}>
          <Show when={props.remote.installed} fallback={mx("card.notInstalled")}>
            <span class={BADGE_OK}>{mx("card.installed")}</span>
          </Show>
          <StateExtras plugin={props.item.id} remote={props.remote} ownSource={props.remote.installed ? props.remote.source : null} />
        </span>
        <Show when={!props.remote.installed}>
          <div class={MK_ACTS2}>
            <Show
              when={props.remote.compatible}
              fallback={
                <Button disabled title={mx("card.needsTitle", { range: props.remote.papote ?? "?" })} data-action="add-plugin">
                  {mx("card.addTo", { workspace: props.workspaceName })}
                </Button>
              }
            >
              <ButtonLink
                href={pageHref()}
                aria-label={mx("card.addToLabel", { name: props.item.name, workspace: props.workspaceName })}
                data-action="add-plugin"
                onPress={(e) => { followLink(e, pageHref()); }}
              >
                {mx("card.addTo", { workspace: props.workspaceName })}
              </ButtonLink>
            </Show>
          </div>
        </Show>
      </div>
    </article>
  );
}
