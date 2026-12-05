// The window: top bar, connection strip, then the page the address names.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Switch, createEffect, createSignal, on, onCleanup } from "solid-js";
import { useWorkspace, workspaceOf, workspaces } from "../state/client";
import { dockWidth } from "../state/layout";
import { entryTarget, followLink, fragment, navigate, route, workspaceParam } from "../state/router";
import { ConnectionBanner } from "./frame/ConnectionBanner";
import { APP_FRAME, PageColumn } from "./frame/Layout";
import { DevRestartHost } from "./frame/DevRestartHost";
import { Toasts } from "./frame/Toasts";
import { InstallGrantsHost } from "./settings/InstallGrantsHost";
import { LearnDialog } from "./dock/LearnDialog";
import { NoProviderDialog } from "./frame/NoProviderDialog";
import { UnlockPrompt } from "./secrets/UnlockPrompt";
import { ShellMenuHost } from "./plugins/ShellMenu";
import { ContextMenuHost } from "./lib/ContextMenuHost";
import { Topbar } from "./frame/Topbar";
import { WorkspaceView } from "./frame/WorkspaceView";
import { Home } from "./Home";
import { KeymapHost } from "./keys/KeymapHost";
import { SettingsView } from "./settings/SettingsView";
import { LOADING_LINE, VIEW_ERROR } from "./look";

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
  // An old address of a page that moved (the workspace's Plugins page): replaced, not pushed.
  createEffect(() => {
    const r = route();
    if (r.name === "redirect") navigate(r.to, { replace: true });
  });
  createEffect(() => {
    const w = current();
    const where = settings() ? "Settings · " : "";
    document.title = w ? `${where}${w.name} · Papote` : `${where}Papote`;
  });

  return (
    <div
      class={APP_FRAME}
      style={dockWidth() === null ? undefined : { "--dock-w-user": `${String(dockWidth() ?? 0)}px` }}
    >
      <Topbar workspace={current()} settings={settings() !== null} />
      <ConnectionBanner />
      <Switch>
        <Match when={route().name === "home" || route().name === "conversations"}>
          <Home full={route().name === "conversations"} />
        </Match>
        <Match when={settings()}>
          {(r) => <SettingsView category={r().category} plugin={r().plugin} install={r().install === true} installFrom={r().from ?? null} workspace={slug()} />}
        </Match>
        <Match when={slug()}>{(s) => <WorkspaceView slug={s()} />}</Match>
        <Match when={(() => { const r = route(); return r.name === "entry" ? r.conversation : null; })()}>
          {(id) => <Entry conversation={id()} />}
        </Match>
        {/* Replaced at once by the effect above: nothing to draw meanwhile. */}
        <Match when={route().name === "redirect"}>{null}</Match>
        <Match when={true}>
          <PageColumn>
            <div class={VIEW_ERROR} role="alert">
              Nothing lives at this address.{" "}
              <a href="/" onClick={(e) => { followLink(e, "/"); }}>Go to Home</a>
            </div>
          </PageColumn>
        </Match>
      </Switch>
      <Toasts />
      <DevRestartHost />
      <InstallGrantsHost />
      <LearnDialog />
      <NoProviderDialog />
      <UnlockPrompt />
      <ShellMenuHost />
      <ContextMenuHost />
      <KeymapHost workspace={slug()} />
    </div>
  );
}

/**
 * `/c/<id>`: finds the conversation's workspace, then replaces itself with its address; one
 * outside any workspace opens in Home's panel, `/?c=<id>`.
 */
function Entry(props: { conversation: string }) {
  const [error, setError] = createSignal<string | null>(null);
  createEffect(on(() => props.conversation, (id) => {
    // Leaving the address (or a new id) gives the subscription up at once.
    const abandon = new AbortController();
    onCleanup(() => { abandon.abort(); });
    setError(null);
    workspaceOf(id, abandon.signal).then(
      (slug) => { if (!abandon.signal.aborted) navigate(entryTarget(id, slug, fragment()), { replace: true }); },
      (err: unknown) => {
        if (!abandon.signal.aborted) setError(err instanceof Error ? err.message : "No such conversation.");
      },
    );
  }));
  return (
    <PageColumn>
      <Switch fallback={<p class={LOADING_LINE} role="status">Opening the conversation…</p>}>
        <Match when={error()}>
          {(m) => (
            <div class={VIEW_ERROR} role="alert">
              This conversation could not be opened: {m()}{" "}
              <a href="/" onClick={(e) => { followLink(e, "/"); }}>Go to Home</a>
            </div>
          )}
        </Match>
      </Switch>
    </PageColumn>
  );
}
