// The window: top bar, connection strip, then the page the address names. The top bar and each
// page are views a power plugin may replace or wrap (Replaceable); its style sheets, its modules
// and its overlay layer are mounted last, then the consent layer (ui/consent), which no plugin
// replaces.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createEffect, createSignal, on, onCleanup, type JSX } from "solid-js";
import { useWorkspace, workspaceOf, workspaces } from "../state/client";
import { dockWidth } from "../state/layout";
import { entryTarget, followLink, fragment, navigate, route, workspaceParam } from "../state/router";
import { redirectTarget } from "../state/routes";
import { et, failedLine } from "../state/emptyStrings";
import { TopicFailure } from "../state/workspaceOf";
import { NotFound, namesNothing } from "./brand/NotFound";
import { ConnectionBanner } from "./frame/ConnectionBanner";
import { SafeModeBanner } from "./frame/SafeModeBanner";
import { APP_FRAME, PageColumn } from "./frame/Layout";
import { DevRestartHost } from "./frame/DevRestartHost";
import { PageBoundary, lazyPage } from "./frame/PageBoundary";
import { GearIcon } from "./icons";
import { Toasts } from "./frame/Toasts";
import { InstallGrantsHost } from "./settings/InstallGrantsHost";
import { StartGrantsHost } from "./settings/StartGrantsHost";
import { LearnDialog } from "./dock/LearnDialog";
import { EndDialog, EndKey } from "./dock/EndDialog";
import { NoProviderDialog } from "./frame/NoProviderDialog";
import { UnlockPrompt } from "./secrets/UnlockPrompt";
import { StartConversationsDialog } from "./cards/StartConversationsDialog";
import { ShellMenuHost } from "./plugins/ShellMenu";
import { SecretCloseDialog } from "./dock/SecretCloseDialog";
import { StartDialogHost } from "./prepared/StartDialog";
import { InjectPlace } from "./plugins/InjectPlace";
import { PluginStyles } from "./plugins/PluginStyles";
import { Replaceable } from "./plugins/Replaceable";
import { UiModules } from "./plugins/UiModules";
import { ConsentLayer } from "./consent/ConsentLayer";
import { ContextMenuHost } from "./lib/ContextMenuHost";
import { guardZonePresses } from "./lib/trustedPress";
import { Topbar } from "./frame/Topbar";
import { WorkspaceView } from "./frame/WorkspaceView";
import { Home } from "./Home";
import { KeymapHost } from "./keys/KeymapHost";
import { LOADING_LINE, VIEW_ERROR } from "./look";

// Settings is a large area: loaded when first opened, not with the first screen. Its anchor
// ring (SettingsView's own effect) runs once it mounts, so a link to an anchor still works.
// SettingsView draws the workspace's frame itself (the conversations panel beside the page), so a
// failed load would take the conversation with it: the boundary draws that frame around the error.
const SettingsView = lazyPage(() => import("./settings/SettingsView").then((m) => m.SettingsView));

/** The frame Settings draws, around its failure: the workspace's, with its conversations; none without a workspace. */
export function settingsFrame(slug: () => string | null) {
  return (failed: () => JSX.Element) => (
    <Show when={slug()} fallback={<PageColumn main>{failed()}</PageColumn>}>
      {(s) => <WorkspaceView slug={s()} page={{ label: et("page.settings"), icon: () => <GearIcon />, render: () => <main class="flex flex-1 flex-col" data-page-failed="settings">{failed()}</main> }} />}
    </Show>
  );
}

export function App() {
  const slug = () => {
    const r = route();
    if (r.name === "workspace") return r.slug;
    // Settings is about `?ws=`, or the first workspace until the address names one.
    if (r.name === "settings") return workspaceParam() ?? workspaces.list[0]?.slug ?? null;
    return null;
  };
  const settings = () => {
    const r = route();
    return r.name === "settings" ? r : null;
  };
  // The top bar names the open workspace from its own subscription (shared with the view).
  const ws = useWorkspace(slug);
  const current = () => {
    const data: WorkspaceSnapshot | undefined = ws().data;
    return data?.workspace ?? workspaces.list.find((w) => w.slug === slug()) ?? null;
  };
  // An old address of a page that moved (the workspace's Plugins page, a Settings page of the
  // earlier flat list): replaced, not pushed. A Settings one keeps its query and fragment.
  createEffect(() => {
    const r = route();
    if (r.name === "redirect") navigate(redirectTarget(r, window.location.search, window.location.hash), { replace: true });
  });
  createEffect(() => {
    const w = current();
    const where = settings() ? "Settings · " : "";
    document.title = w ? `${where}${w.name} · Papote` : `${where}Papote`;
  });

  // Levels, grants, Always deny, risk sizes, secrets and card answers change only by the person's own press.
  const pressGuard = new AbortController();
  guardZonePresses(pressGuard.signal);
  onCleanup(() => { pressGuard.abort(); });

  return (
    <div
      class={APP_FRAME}
      style={dockWidth() === null ? undefined : { "--dock-w-user": `${String(dockWidth() ?? 0)}px` }}
    >
      <Replaceable id="shell.topbar">
        <Topbar workspace={current()} settings={settings() !== null} />
      </Replaceable>
      <ConnectionBanner />
      <SafeModeBanner />
      <Switch>
        <Match when={route().name === "home" || route().name === "conversations"}>
          <Replaceable id="shell.home">
            <Home full={route().name === "conversations"} />
          </Replaceable>
        </Match>
        <Match when={settings()}>
          {(r) => (
            <Replaceable id="shell.settings">
              <PageBoundary page={et("page.settings")} frame={settingsFrame(slug)}>
                <SettingsView category={r().category} page={r().page} plugin={r().plugin} install={r().install === true} installFrom={r().from ?? null} mcp={r().mcp ?? null} workspace={slug()} />
              </PageBoundary>
            </Replaceable>
          )}
        </Match>
        <Match when={slug()}>
          {(s) => (
            <Replaceable id="workspace.view">
              <WorkspaceView slug={s()} />
            </Replaceable>
          )}
        </Match>
        <Match when={(() => { const r = route(); return r.name === "entry" ? r.conversation : null; })()}>
          {(id) => <Entry conversation={id()} />}
        </Match>
        {/* Replaced at once by the effect above: nothing to draw meanwhile. */}
        <Match when={route().name === "redirect"}>{null}</Match>
        <Match when={true}>
          <PageColumn main>
            <NotFound title={et("notFound.address")} line={et("notFound.addressLine")} action={et("notFound.home")} href="/" name="address" />
          </PageColumn>
        </Match>
      </Switch>
      <Toasts />
      <DevRestartHost />
      <InstallGrantsHost />
      <StartGrantsHost />
      <LearnDialog />
      <EndDialog />
      <SecretCloseDialog />
      <EndKey />
      <NoProviderDialog />
      <UnlockPrompt />
      <StartConversationsDialog />
      <ShellMenuHost />
      <StartDialogHost />
      <ContextMenuHost />
      <KeymapHost workspace={slug()} />
      {/* Power plugins' interface changes: their style sheets, their modules, and the overlay layer last, over everything. */}
      <PluginStyles />
      <UiModules />
      <InjectPlace place="overlay" />
      {/* The consent cards while plugin code shares the window: outside every Replaceable, in the top layer. */}
      <ConsentLayer />
    </div>
  );
}

/**
 * `/c/<id>`: finds the conversation's workspace, then replaces itself with its address; one
 * outside any workspace opens in Home's panel, `/?c=<id>`. No such conversation (told by the
 * topic's code, `namesNothing`) is the neutral not-found state; any other failure a danger notice
 * with why.
 */
export function Entry(props: { conversation: string }) {
  const [failure, setFailure] = createSignal<{ notFound: boolean; message: string | null } | null>(null);
  createEffect(on(() => props.conversation, (id) => {
    // Leaving the address (or a new id) gives the subscription up at once.
    const abandon = new AbortController();
    onCleanup(() => { abandon.abort(); });
    setFailure(null);
    workspaceOf(id, abandon.signal).then(
      (slug) => { if (!abandon.signal.aborted) navigate(entryTarget(id, slug, fragment()), { replace: true }); },
      (err: unknown) => {
        if (abandon.signal.aborted) return;
        setFailure({ notFound: err instanceof TopicFailure && namesNothing(err.code), message: err instanceof Error ? err.message : null });
      },
    );
  }));
  // The page's `main`: what it shows is all the page holds, whether it opens, is not found or failed.
  return (
    <PageColumn main>
      <Switch fallback={<p class={LOADING_LINE} role="status">Opening the conversation…</p>}>
        <Match when={failure()?.notFound}>
          <NotFound title={et("notFound.conversation")} line={et("notFound.conversationLine")} action={et("notFound.home")} href="/" name="conversation" />
        </Match>
        <Match when={failure()}>
          {(f) => (
            <div class={VIEW_ERROR} role="alert" data-view-error="conversation">
              {failedLine("failed.conversation", f().message)}{" "}
              <a href="/" onClick={(e) => { followLink(e, "/"); }}>{et("notFound.home")}</a>
            </div>
          )}
        </Match>
      </Switch>
    </PageColumn>
  );
}
