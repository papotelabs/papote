// One plugin of Settings › Marketplace, as the mockup's `.mk-card`: logo, name, publisher and
// origin badge; a one-line description; category, version and source; its state and its action.
// The whole card opens the plugin's store page (`/settings/marketplace/<plugin>`): the name is
// the link a keyboard reaches, and a click elsewhere on the card follows it too. Open stays its
// own action, to the plugin's tab.
//
// The state and action are for the workspace the page is opened in (`?ws`): Added (Open, Remove…)
// or not added (Add to <workspace>…). The mockup's "Add to a workspace… ▾" menu of every workspace
// is not drawn: the page reads one workspace's plugins.
//
// Its right-click menu (settingsMenus.ts) holds the same actions, with Open settings and Reload
// (a source row's Reload, for this plugin alone: the outcome in a toast, new permissions asked
// for in the same confirmation).
//
// What the saved sources say of it (RemoteLines): "Also in <source> <version>", "Also available
// from <source>" for one installed from a file, the update its own source offers (Update is drawn
// off until step 10) and "source unreachable" when that source has a problem.

import { Match, Show, Switch, createEffect, on } from "solid-js";
import { sourceLine, type MarketItem } from "../../state/marketplace";
import { sourceName } from "../../state/marketRemote";
import { sourcesState } from "../../state/pluginSources";
import { AlsoLines, StateExtras } from "./RemoteLines";
import { UpdateAction } from "./UpdateAction";
import { followLink, navigate, pluginSettingsHref, showAddedParam, storeHref, workspaceHref } from "../../state/router";
import { toasts } from "../../state/toasts";
import { folderLine, needsFolder, pluginLine } from "../../state/unusable";
import { PWARN_LINE } from "../plugins/grantLook";
import { SetFolderLink } from "../plugins/UnusableNote";
import { BADGE_NON } from "./look";
import { MK_ACTS2, MK_BLOCKED, MK_CARD, MK_DESC, MK_DESC_BAD, MK_FOOT, MK_ID, MK_META, MK_OPEN, MK_STATE, MK_TOP } from "./marketLook";
import { PluginChangeButton } from "./PluginChangeButton";
import { OriginBadge, ShadowNotice } from "./OriginBadge";
import { PluginLogo } from "./PluginLogo";
import { RequiredByNote } from "./RequiredByNote";
import { BADGE_BAD, BADGE_CORE, BADGE_OK } from "../look";
import { xp } from "../../state/experimentalStrings";
import { ButtonLink, Glyph } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { GrantNewDialog } from "./GrantNewDialog";
import { pluginCardEntries } from "./settingsMenus";
import { createSourceReload } from "./sourceReload";

/** The card's state word, for `data-state`: refused wins over added. */
function cardState(item: MarketItem): "refused" | "added" | "available" {
  if (item.refused) return "refused";
  return item.added ? "added" : "available";
}

/**
 * `query`: the Marketplace search the card is shown under, carried to the store page for its back
 * link, with the address's `?show=added` (this workspace's plugins) when on.
 */
export function MarketplaceCard(props: {
  item: MarketItem;
  workspace: string;
  workspaceName: string;
  query: string | null;
  nameOf: (id: string) => string;
}) {
  const openHref = () => {
    const tab = props.item.tab;
    return tab === null ? null : workspaceHref(props.workspace, null, tab);
  };
  const blockedId = () => `mk-blocked-${props.item.id}`;
  /** The saved source its installed version came from, if any: it updates from there only. */
  const ownSource = () => {
    const o = props.item.origin;
    return o?.kind === "installed" && o.origin.kind === "source" ? o.origin.id : null;
  };
  const pageHref = () => storeHref(props.item.id, props.workspace, props.query, showAddedParam());
  const change = (mode: "add" | "remove") => ({
    mode,
    workspace: props.workspace,
    workspaceName: props.workspaceName,
    plugin: props.item.id,
    name: props.item.name,
    nameOf: props.nameOf,
  });
  const reload = createSourceReload(() => [props.item.id], (key) => props.nameOf(key));
  // What a Reload did, said once it is done (the card has no line for it).
  createEffect(on(reload.summary, (line) => {
    if (line === null) return;
    const error = reload.errors()[0]?.text;
    toasts.pushView(reload, "reload", props.item.name, { text: error ?? line, tone: error ? "danger" : "success" }, null);
  }, { defer: true }));
  const menu = (card: HTMLElement) => pluginCardEntries(
    {
      id: props.item.id,
      added: props.item.added,
      refused: props.item.refused,
      hasTab: openHref() !== null,
      removeBlocked: props.item.requiredBy.length > 0,
      reloading: reload.busy(),
      workspaceName: props.workspaceName,
    },
    {
      open: () => { const href = openHref(); if (href !== null) navigate(href); },
      page: () => { navigate(pageHref()); },
      settings: () => { navigate(pluginSettingsHref(props.item.id, props.workspace)); },
      reload: () => void reload.reload(),
      // As a press on the card's own Add… or Remove…, whose confirmation it opens.
      change: () => { card.querySelector<HTMLButtonElement>('[data-action="add-plugin"], [data-action="remove-plugin"]')?.click(); },
    },
  );
  // A click on the card's body (not on a link, a button or selected text) opens the store page.
  const onCardClick = (e: MouseEvent) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    if (e.target instanceof Element && e.target.closest("a, button, input, select, textarea, dialog")) return;
    if ((window.getSelection()?.toString() ?? "") !== "") return;
    navigate(pageHref());
  };
  return (
    <article
      class={MK_CARD}
      aria-label={props.item.name}
      data-plugin={props.item.id}
      data-added={props.item.added ? "true" : "false"}
      onClick={onCardClick}
      ref={(el) => { contextMenu(el, () => menu(el)); }}
    >
      <Show when={reload.asking()}>
        <GrantNewDialog grants={reload.grants()} nameOf={(key) => props.nameOf(key)} onClose={reload.answered} />
      </Show>
      <div class={MK_TOP}>
        <PluginLogo plugin={props.item.id} name={props.item.name} logo={props.item.logo} icon={props.item.icon} mark={props.item.mark} size="md" />
        <div class={MK_ID}>
          <b>
            <a class={MK_OPEN} href={pageHref()} data-action="open-store-page" onClick={(e) => { followLink(e, pageHref()); }}>
              {props.item.name}
            </a>
          </b>
          <Show when={props.item.publisher} fallback={<span class="truncate font-mono text-xs text-muted">{props.item.id}</span>}>
            {(p) => <span class="truncate text-xs text-muted" title={p()}>by {p()}</span>}
          </Show>
        </div>
        <OriginBadge origin={props.item.origin} />
      </div>
      <Show
        when={!props.item.refused}
        fallback={<p class={MK_DESC_BAD} title={props.item.error ?? undefined}>{props.item.error ?? "Its plugin.json was refused."}</p>}
      >
        <p class={MK_DESC} title={props.item.description}>
          {props.item.description || "No description."}
        </p>
      </Show>
      <Show when={!props.item.refused && pluginLine(props.item.unusable, props.item.added)}>
        {(line) => (
          <p class={PWARN_LINE} data-unusable-line={props.item.id}>
            <Glyph name="triangle-alert" />
            <span>{line()}</span>
          </p>
        )}
      </Show>
      <Show when={!props.item.refused && needsFolder(props.item.unusable)}>
        <p class={PWARN_LINE} data-folder-line={props.item.id}>
          <Glyph name="triangle-alert" />
          <span>
            {folderLine(props.item.added)} <SetFolderLink workspace={props.workspace} />
          </span>
        </p>
      </Show>
      <div class={MK_META}>
        <Show when={props.item.experimental === true}>
          <span class={BADGE_CORE} data-experimental="" title={xp("experimentalPlugins.badgeTitle")}>{xp("experimentalPlugins.badge")}</span>
        </Show>
        <Show when={props.item.category}>{(c) => <span class={BADGE_NON} data-category={c()}>{c()}</span>}</Show>
        <span>
          <Show when={props.item.version}>{(v) => <>v{v()} · </>}</Show>
          {sourceLine(props.item.origin, (id) => sourceName(id, sourcesState.sources))}
        </span>
      </div>
      <ShadowNotice origin={props.item.origin} />
      <Show when={props.item.remote}>{(r) => <AlsoLines remote={r()} ownSource={ownSource()} />}</Show>
      <div class={MK_FOOT}>
        <span class={MK_STATE} data-state={cardState(props.item)}>
          <Switch>
            <Match when={props.item.refused}>
              <span class={BADGE_BAD}>refused</span> not loaded
            </Match>
            <Match when={props.item.added && props.item.state === "failed"}>
              <span class={BADGE_OK}>✓ Added</span>
              <span class={BADGE_BAD} title={props.item.error ?? undefined}>failed in {props.workspaceName}</span>
            </Match>
            <Match when={props.item.added}>
              <span class={BADGE_OK}>✓ Added</span> to {props.workspaceName}
            </Match>
            <Match when={true}>Not added to {props.workspaceName}</Match>
          </Switch>
          <StateExtras plugin={props.item.id} remote={props.item.remote} ownSource={ownSource()} />
        </span>
        <Show when={!props.item.refused}>
          <div class={MK_ACTS2}>
            <Show
              when={props.item.added}
              fallback={<PluginChangeButton tone="primary" change={change("add")} />}
            >
              <Show when={openHref()}>
                {(href) => (
                  <ButtonLink
                    href={href()}
                    aria-label={`Open ${props.item.name}`}
                    data-action="open-plugin"
                    onPress={(e) => { followLink(e, href()); }}
                  >
                    Open
                  </ButtonLink>
                )}
              </Show>
              <PluginChangeButton
                emphasis="low"
                change={change("remove")}
                blockedBy={props.item.requiredBy}
                describedBy={blockedId()}
              />
            </Show>
            <UpdateAction plugin={props.item.id} name={props.item.name} workspace={{ slug: props.workspace, name: props.workspaceName }} />
          </div>
        </Show>
        <Show when={!props.item.refused && props.item.added && props.item.requiredBy.length > 0}>
          <RequiredByNote
            id={blockedId()}
            class={MK_BLOCKED}
            by={props.item.requiredBy}
            workspace={props.workspace}
            query={props.query}
            nameOf={props.nameOf}
          />
        </Show>
      </div>
    </article>
  );
}
