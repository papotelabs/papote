// Home (`/`): the prompt and your workspaces, with the conversations panel on the right listing
// every conversation, those outside any workspace first (wiki: App shell and workspace, Home).
// `/conversations` is its full view: the open conversation in the page, on the left, and the same
// list in the panel column on the right (decided with the person 2026-11-19).

import { For, Match, Show, Switch, createMemo } from "solid-js";
import { useConversations, workspaces } from "../state/client";
import { groupConversations, presentConversations } from "../state/conversationGroups";
import { setPhoneConvo, setStartingNew } from "../state/layout";
import { conversationParam, followLink, navigate, withConversation } from "../state/router";
import { workspaceCardHref } from "../state/placeMemory";
import { ConversationList, Dock, type ListSource } from "./dock/Dock";
import { FullConversation } from "./dock/FullConversation";
import { CONVERSATIONS_PANE, FrameShell, PageColumn } from "./frame/Layout";
import { ConversationsRail, PhoneTabbar, Splitter } from "./frame/PanelChrome";
import { cx } from "./lib/native";
import { HomePrompt } from "./HomePrompt";
import { BubbleIcon, HomeIcon } from "./icons";
import { DOCK } from "./dock/look";
import { LOADING_LINE } from "./look";
import { EmptyState } from "./brand/EmptyState";
import { FirstRun } from "./FirstRun";
import { et } from "../state/emptyStrings";
import { WorkspaceAvatar } from "./brand/Avatar";
import { Logo, Wordmark } from "./brand/Logo";
import { Button } from "./lib";
import { PluginLogo } from "./settings/PluginLogo";
import { listText } from "../state/catalog";
import { wt, wtCount } from "../state/workspaceStrings";
import { NewWorkspaceDialog } from "./workspace/NewWorkspaceDialog";
import { closeNewWorkspace, newWorkspaceOpen, openNewWorkspace } from "../state/newWorkspaceFlowDraft";
import { createWorkspaceMenu } from "./workspace/WorkspaceMenu";

export function Home(props: { full: boolean }) {
  const topic = useConversations();
  const conversations = () => topic().data?.conversations ?? {};
  const groups = createMemo(() => groupConversations(conversations(), workspaces.list));
  const list = createMemo((): ListSource => ({ status: topic().status, error: topic().error, groups: groups() }));
  const needsYou = createMemo(() => presentConversations(conversations()).filter((c) => c.state === "needs-you" || c.state === "interrupted").length);
  /** The open conversation's workspace: a workspace card keeps it open only if it is that one's. */
  const openIn = () => {
    const id = conversationParam();
    // `Object.hasOwn`: the id comes from the address, so `?c=constructor` must not find a function.
    const all = conversations();
    return id !== null && Object.hasOwn(all, id) ? all[id]?.workspace ?? null : null;
  };
  /** The full view's ＋ New: the form opens in the page, which a phone then shows. */
  const startNew = () => {
    navigate(withConversation(null));
    setStartingNew(true);
    setPhoneConvo(false);
  };
  return (
    <>
      <FrameShell home>
        <PageColumn fixed={props.full} keep="frame.page.home">
          <Show when={props.full} fallback={<HomePage openIn={openIn()} />}>
            <main class={cx(DOCK, "flex flex-1")} id="conversations-page">
              <FullConversation />
            </main>
          </Show>
        </PageColumn>
        <aside class={cx(DOCK, CONVERSATIONS_PANE)} aria-label="Conversations" id="conversations-panel">
          <Splitter />
          <Show when={props.full} fallback={<Dock workspace={null} list={list()} />}>
            <ConversationList list={list()} frame={null} label="Conversations, by workspace" workspaceName={null} full onNew={startNew} />
          </Show>
        </aside>
        <ConversationsRail needsYou={needsYou()} />
      </FrameShell>
      <PhoneTabbar
        pageLabel={props.full ? "Conversation" : "Home"}
        pageIcon={props.full ? <BubbleIcon /> : <HomeIcon />}
        sideLabel={props.full ? "List" : undefined}
        needsYou={needsYou()}
      />
    </>
  );
}

/** A workspace on Home: a card that is a link, its border in the accent on hover. */
const WORKSPACE_CARD = cx(
  "flex min-inline-0 flex-col gap-3 rounded-lg border border-border bg-surface p-4 text-start text-inherit no-underline shadow-[0_1px_2px_rgb(40_30_10/0.04)]",
  "hover:border-accent hover:shadow-card",
);

/**
 * How many plugin chips a card shows before "+n more": two rows or so, so a big workspace's card
 * does not tower over the others. One left over is shown rather than "+1 more", which takes as much room.
 */
const CARD_PLUGINS = 6;
function shownPlugins<T>(plugins: readonly T[]): readonly T[] {
  return plugins.length <= CARD_PLUGINS + 1 ? plugins : plugins.slice(0, CARD_PLUGINS);
}
function hiddenPlugins<T>(plugins: readonly T[]): readonly T[] {
  return plugins.slice(shownPlugins(plugins).length);
}

function HomePage(props: { openIn: string | null }) {
  /** A card's address: the workspace, with the open conversation if it lives there. */
  const cardHref = (slug: string) => workspaceCardHref(slug, props.openIn === slug ? conversationParam() : null);
  const adding = () => newWorkspaceOpen("home");
  const setAdding = (open: boolean) => { if (open) openNewWorkspace("home"); else closeNewWorkspace(); };
  let addButton: HTMLButtonElement | undefined;
  // A deleted card leaves the page: focus then goes to New workspace, in the same section.
  const menu = createWorkspaceMenu({ id: "ws-card-menu", hrefOf: cardHref, fallback: () => addButton });
  return (
    <main class="mx-auto flex inline-full max-inline-[68rem] flex-col gap-6 px-5 py-6" id="home">
      <section class="flex flex-col items-center gap-4 pbs-4 text-center">
        {/* The brand lockup, which the top bar leaves to its mark alone (the person, 2026-11-19). */}
        <div class="flex items-center gap-3 pbe-2 [--logo-ground:var(--bg)]" data-logo="lockup" role="img" aria-label="Papote">
          <Logo size={48} />
          <Wordmark height={48} />
        </div>
        <h1 class="text-xxl leading-[1.15] tracking-[-0.02em]">What do you want to do?</h1>
        <p class="text-md text-muted">Open a workspace and use it, or ask for a change while you do.</p>
        <HomePrompt />
      </section>
      <section aria-labelledby="ws-heading">
        <div class="mbe-3 flex flex-wrap items-baseline gap-3">
          <h2 class="text-lg" id="ws-heading">Your workspaces</h2>
          <span class="text-sm text-muted">{et("home.workspacesLine")}</span>
          <span class="flex-1" />
          <Button ref={(el) => { addButton = el; }} icon="plus" size="large" data-action="new-workspace" aria-haspopup="dialog" onPress={() => { setAdding(true); }}>
            {wt("new.button")}
          </Button>
        </div>
        <Switch>
          <Match when={workspaces.status === "loading"}>
            <p class={LOADING_LINE} role="status">{wt("home.loading")}</p>
          </Match>
          <Match when={workspaces.status === "error"}>
            <EmptyState figure="slip" area="page" ground="bg" level={3} title={et("home.error")} role="alert" name="workspaces-error">
              {workspaces.error ?? "unknown error"}
            </EmptyState>
          </Match>
          <Match when={workspaces.status === "ready" && workspaces.list.length === 0}>
            <FirstRun onCreate={() => { setAdding(true); }} />
          </Match>
          <Match when={workspaces.status === "ready"}>
            <div class="grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-4">
              <For each={workspaces.list}>
                {(ws) => (
                  <a
                    class={WORKSPACE_CARD}
                    href={cardHref(ws.slug)}
                    data-workspace={ws.slug}
                    onClick={(e) => { followLink(e, cardHref(ws.slug)); }}
                    {...menu.triggers(ws.slug)}
                  >
                    <div class="flex items-center gap-2">
                      <WorkspaceAvatar slug={ws.slug} avatar={ws.avatar} size={40} />
                    </div>
                    <div class="min-inline-0">
                      <h3 class="text-md truncate" title={ws.name}>{ws.name}</h3>
                    </div>
                    <Show when={ws.plugins.length > 0} fallback={<p class="text-sm text-muted" data-empty="plugins">{wt("card.noPlugins")}</p>}>
                      <ul class="m-0 flex list-none flex-wrap gap-1.5 p-0" aria-label={wt("card.plugins")} data-plugins>
                        <For each={shownPlugins(ws.plugins)}>
                          {(p) => (
                            <li class="flex items-center gap-[0.4rem] rounded-full border border-border bg-bg p-[0.15rem] pe-[0.6rem] text-xs" data-plugin={p.id}>
                              <PluginLogo plugin={p.id} name={p.name} logo={p.logo} icon={p.icon} mark={p.mark} size="xs" />
                              {p.name}
                            </li>
                          )}
                        </For>
                        <Show when={hiddenPlugins(ws.plugins).length > 0}>
                          {(() => {
                            const names = () => listText(hiddenPlugins(ws.plugins).map((p) => p.name));
                            return (
                              <li
                                class="flex items-center rounded-full border border-dashed border-border px-[0.6rem] py-[0.15rem] text-xs text-muted"
                                data-plugins-more
                                title={names()}
                                aria-label={wt("card.moreLabel", { names: names() })}
                              >
                                {wtCount("card.more", hiddenPlugins(ws.plugins).length)}
                              </li>
                            );
                          })()}
                        </Show>
                      </ul>
                    </Show>
                  </a>
                )}
              </For>
            </div>
          </Match>
        </Switch>
        {menu.view}
        <NewWorkspaceDialog open={adding()} opener="home" onClose={() => { setAdding(false); }} />
      </section>
    </main>
  );
}
