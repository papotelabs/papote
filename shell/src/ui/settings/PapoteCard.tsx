// Settings › General's Papote card: the version and channel, then the update's state with its
// buttons (wiki: Updates and distribution › Where it shows; mockup settings-general). The states
// are the app's: available (download it), downloading, ready (install it); the mockup draws only
// "ready", "up to date" and "downloading".

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { Match, Show, Switch, createMemo, createSignal, onCleanup, type Accessor } from "solid-js";
import { connection } from "../../state/client";
import { NOT_DESKTOP_TEXT, updates } from "../../state/updateClient";
import { preflightWatch } from "../../state/preflightWatch";
import { updateView, versionLine, waitLine, type UpdateView } from "../../state/updates";
import { Logo } from "../brand/Logo";
import { MarkdownView, hasMarkdown } from "./MarkdownView";
import { UpdatePreflight } from "./UpdatePreflight";
import { Button, Glyph } from "../lib";
import { CARD, GU_APP, GU_ERRMARK, GU_LINE, GU_LINE_MUTED, GU_LOGO, GU_NEW, GU_NEWS, GU_OKMARK, GU_STATE, NOTE_LINE, PROG, PROG_IND } from "./look";
import { NMAIN, NMETA, NOTICE_BAD } from "../look";

/** How often the relative time of the last check is written again while the page is open. */
const NOW_TICK_MS = 30_000;

/** A command is under way: the card's command buttons wait. */
const busy = () => updates.state.command !== null;

/** The card's `data-update-state`: the app's state kind, or why there is none yet. */
function cardState(): string {
  const kind = updates.state.status?.state.kind;
  if (kind !== undefined) return kind;
  return updates.state.desktop ? "loading" : "browser";
}

export function PapoteCard() {
  return (
    <section class={CARD} id="papote" aria-labelledby="gu-h" data-update-state={cardState()}>
      <div class={GU_APP}>
        <Logo size={40} class={GU_LOGO} />
        <div class={NMAIN}>
          <h2 id="gu-h">Papote</h2>
          <Show when={updates.state.status} fallback={<BackendVersion />}>{(s) => <span class={NMETA}>{versionLine(s())}</span>}</Show>
        </div>
      </div>
      <Switch>
        <Match when={!updates.state.desktop}>
          <div class={GU_STATE}>
            <p class={GU_LINE_MUTED} data-part="not-desktop">{NOT_DESKTOP_TEXT}</p>
          </div>
        </Match>
        <Match when={updates.state.status === null && updates.state.loadError}>
          {(err) => (
            <div class={GU_STATE}>
              <div class={NOTICE_BAD} role="alert">Papote's version could not be read: {err()}</div>
            </div>
          )}
        </Match>
        <Match when={updates.state.status === null}>
          <div class={GU_STATE}><output class={GU_LINE_MUTED}>Reading Papote's version…</output></div>
        </Match>
        <Match when={updates.state.status}>{(s) => <UpdateStatusPanel status={s()} />}</Match>
      </Switch>
      <Show when={updates.state.actionError}>
        {(err) => <div class={NOTICE_BAD} role="alert" data-part="update-refused">{err()}</div>}
      </Show>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>Signed releases only, checked before install.</span>
      </div>
    </section>
  );
}

/**
 * Outside the desktop app the app's version is not known; the backend's, from its `hello`, is
 * the nearest, and said to be the backend's.
 */
function BackendVersion() {
  const server = () => {
    const s = connection.status();
    return !updates.state.desktop && s.kind === "ready" ? s.server.server : null;
  };
  return <Show when={server()}>{(v) => <span class={NMETA} data-part="backend-version">Backend papote-server {v()}</span>}</Show>;
}

/** The update's state under the version line, one branch per kind of UpdateView. */
function UpdateStatusPanel(props: { status: UpdateStatus }) {
  // The relative times (the last check, the pre-flight's last changes) move on while the page is open.
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), NOW_TICK_MS);
  onCleanup(() => { clearInterval(timer); });
  const view = createMemo(() => updateView(props.status, now()));
  const [preflightOpen, setPreflightOpen] = createSignal(false);

  return (
    <div class={GU_STATE} aria-live="polite">
      <Switch>
        <Match when={pick(view(), "up-to-date")}>
          {(v) => (
            <div class={GU_LINE}>
              <span class={GU_OKMARK} aria-hidden="true">✓</span>
              <span><b>Papote is up to date</b> <span class="text-muted">· checked {v().checked}</span></span>
              <span class="flex-1" />
              <CheckNowButton />
            </div>
          )}
        </Match>
        <Match when={pick(view(), "not-checked")}>
          <div class={GU_LINE}>
            <span class="text-muted">Not checked yet</span>
            <span class="flex-1" />
            <CheckNowButton />
          </div>
        </Match>
        <Match when={pick(view(), "checking")}>
          <output class={GU_LINE}>
            <span class="ui-spinner-dot" aria-hidden="true" />
            <span>Checking for a new version…</span>
          </output>
        </Match>
        <Match when={pick(view(), "available")}>{(v) => <AvailableState view={v()} />}</Match>
        <Match when={pick(view(), "downloading")}>{(v) => <DownloadingState view={v()} />}</Match>
        <Match when={pick(view(), "ready")}>
          {(v) => <ReadyState view={v()} now={now} preflightOpen={preflightOpen()} onPreflight={setPreflightOpen} />}
        </Match>
        <Match when={pick(view(), "error")}>
          {(v) => (
            <div class={GU_LINE}>
              <span class={GU_ERRMARK} aria-hidden="true">!</span>
              <span data-part="update-error">{v().message}</span>
              <span class="flex-1" />
              <CheckNowButton />
            </div>
          )}
        </Match>
        <Match when={pick(view(), "not-configured")}>
          {(v) => <p class={GU_LINE_MUTED} data-part="update-not-configured">{v().message}</p>}
        </Match>
      </Switch>
    </div>
  );
}

function CheckNowButton() {
  return (
    <Button data-action="update-check" disabled={busy()} onPress={() => void updates.check()}>
      {updates.state.command === "check" ? "Checking…" : "Check now"}
    </Button>
  );
}

function AvailableState(props: { view: ViewOf<"available"> }) {
  return (
    <>
      <div class={GU_LINE}><span class={GU_NEW} aria-hidden="true" /><b>Papote {props.view.version} is ready to download</b></div>
      <Notes notes={props.view.notes} />
      <div class="flex flex-wrap items-center gap-2">
        <Button size="large" tone="primary" data-action="update-download" disabled={busy()} onPress={() => void updates.download()}>
          Download
        </Button>
        <LaterButton version={props.view.version} />
      </div>
      <p class="text-xs text-muted">You can keep working while it downloads. Papote asks before it restarts.</p>
    </>
  );
}

function DownloadingState(props: { view: ViewOf<"downloading"> }) {
  return (
    <>
      <div class={GU_LINE}>
        <b>Downloading {props.view.version}</b>
        <span class="text-muted">· {props.view.size}</span>
        <span class="flex-1" />
        <Button emphasis="low" data-action="update-cancel" disabled={busy()} onPress={() => void updates.cancel()}>
          Cancel
        </Button>
      </div>
      <div
        class={props.view.percent === null ? PROG_IND : PROG}
        role="progressbar"
        aria-label={`Downloading Papote ${props.view.version}`}
        aria-valuemin={0}
        aria-valuemax={props.view.percent === null ? undefined : 100}
        aria-valuenow={props.view.percent ?? undefined}
        aria-valuetext={props.view.size}
      >
        <i style={props.view.percent === null ? undefined : { "inline-size": `${props.view.percent}%` }} />
      </div>
      <p class="text-xs text-muted">
        {updates.state.installAfterDownload
          ? "You can keep working. Then it installs and restarts once no conversation is running."
          : "You can keep working. Papote asks before it restarts."}
      </p>
    </>
  );
}

/** Ready to install: Install and restart opens the pre-flight, or the wait's line while it waits. */
function ReadyState(props: { view: ViewOf<"ready">; now: Accessor<number>; preflightOpen: boolean; onPreflight: (open: boolean) => void }) {
  return (
    <>
      <div class={GU_LINE}><span class={GU_NEW} aria-hidden="true" /><b>Papote {props.view.version} is ready to install</b></div>
      <Notes notes={props.view.notes} />
      <Show
        when={updates.state.installWhenClear}
        fallback={
          <div class="flex flex-wrap items-center gap-2">
            <Button
              size="large"
              tone="primary"
              data-action="update-install"
              aria-haspopup="dialog"
              disabled={busy()}
              onPress={() => { props.onPreflight(true); }}
            >
              {updates.state.command === "install" ? "Installing…" : "Install and restart"}
            </Button>
            <LaterButton version={props.view.version} />
          </div>
        }
      >
        <WaitingLine />
      </Show>
      <p class="text-xs text-muted">Papote closes while it installs and reopens on its own. Your conversations and settings are kept.</p>
      <Show when={props.preflightOpen}>
        <UpdatePreflight version={props.view.version} now={props.now} onClose={() => { props.onPreflight(false); }} />
      </Show>
    </>
  );
}

/** "Installs when 2 conversations finish" and its Cancel, while the install waits. */
function WaitingLine() {
  const text = () => waitLine(preflightWatch());
  return (
    <output class={GU_LINE} data-part="update-waiting">
      <span class="ui-spinner-dot" aria-hidden="true" />
      <b>{text()}</b>
      <span class="flex-1" />
      <Button emphasis="low" data-action="update-cancel-wait" onPress={() => { updates.cancelInstallWhenClear(); }}>
        Cancel
      </Button>
    </output>
  );
}

function LaterButton(props: { version: string }) {
  return (
    <Button
      size="large"
      title="Takes the dot off the Settings gear until Papote starts again"
      data-action="update-later"
      disabled={updates.state.laterVersion === props.version}
      onPress={() => { updates.later(props.version); }}
    >
      Later
    </Button>
  );
}

function Notes(props: { notes: string | null }) {
  return (
    <Show when={hasMarkdown(props.notes) ? props.notes : null}>
      {(notes) => (
        <div class={GU_NEWS}>
          <span class="text-xs text-muted">What's new</span>
          {/* Release notes carry no images: none is listed, so none loads. */}
          <MarkdownView text={notes()} plugin="papote" look="news" />
        </div>
      )}
    </Show>
  );
}

type ViewOf<K extends UpdateView["kind"]> = Extract<UpdateView, { kind: K }>;

/** The view when it is of `kind`, for `<Match when>`; else false. */
function pick<K extends UpdateView["kind"]>(view: UpdateView, kind: K): ViewOf<K> | false {
  return view.kind === kind ? (view as ViewOf<K>) : false;
}
