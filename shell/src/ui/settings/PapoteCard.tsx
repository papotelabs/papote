// Settings › General's Papote card: the version and channel, then the update's state with its
// buttons (wiki: Updates and distribution › Where it shows; mockup settings-general). The states
// are the app's: available (download it), downloading, ready (install it); the mockup draws only
// "ready", "up to date" and "downloading". Check now (CheckNowButton.tsx) may check the plugins
// too, then offer what it found in Update all's confirmation, drawn here as on the Marketplace.

import type { UpdateStatus } from "@bindings/UpdateStatus";
import { Match, Show, Switch, createMemo, createSignal, type Accessor } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { connection } from "../../state/client";
import { NOT_DESKTOP_TEXT, updates } from "../../state/updateClient";
import { preflightWatch } from "../../state/preflightWatch";
import { updateView, versionLine, waitLine, type UpdateView } from "../../state/updates";
import { Logo } from "../brand/Logo";
import { MarkdownView, hasMarkdown } from "./MarkdownView";
import { createNow } from "./now";
import { UpdatePreflight } from "./UpdatePreflight";
import { CheckNowButton } from "./CheckNowButton";
import { UpdateAllDialog } from "./UpdateAllDialog";
import { updateBatch } from "../../state/updateRun";
import { Button, Glyph } from "../lib";
import { copyShownCode } from "../lib/MarkdownTree";
import { gs } from "./generalStrings";
import { CARD, GU_APP, GU_ERRMARK, GU_LINE, GU_LINE_MUTED, GU_LOGO, GU_NEW, GU_NEWS, GU_OKMARK, GU_STATE, NOTE_LINE, PROG, PROG_IND } from "./look";
import { NMAIN, NMETA, NOTICE_BAD } from "../look";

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
          <h2 id="gu-h">{gs("card.name")}</h2>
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
              <div class={NOTICE_BAD} role="alert">{gs("card.readFailed", { message: err() })}</div>
              <InvestigateError surface="settings" area="General: Papote updates" message={gs("card.readFailed", { message: err() })} />
            </div>
          )}
        </Match>
        <Match when={updates.state.status === null}>
          <div class={GU_STATE}><output class={GU_LINE_MUTED}>{gs("card.reading")}</output></div>
        </Match>
        <Match when={updates.state.status}>{(s) => <UpdateStatusPanel status={s()} />}</Match>
      </Switch>
      <Show when={updates.state.actionError}>
        {(err) => <><div class={NOTICE_BAD} role="alert" data-part="update-refused">{err()}</div><InvestigateError surface="settings" area="General: Papote updates" message={err()} /></>}
      </Show>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{gs("card.signed")}</span>
      </div>
      {/* Check now over Papote and the plugins offers what it found here, in Update all's confirmation. */}
      <Show when={updateBatch.phase === "confirm" || updateBatch.phase === "installing"}>
        <UpdateAllDialog />
      </Show>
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
  return <Show when={server()}>{(v) => <span class={NMETA} data-part="backend-version">{gs("card.backend", { version: v() })}</span>}</Show>;
}

/** The update's state under the version line, one branch per kind of UpdateView. */
function UpdateStatusPanel(props: { status: UpdateStatus }) {
  // The relative times (the last check, the pre-flight's last changes) move on while the page is open.
  const now = createNow();
  const view = createMemo(() => updateView(props.status, now()));
  const [preflightOpen, setPreflightOpen] = createSignal(false);

  return (
    <div class={GU_STATE}>
      {/* Only the state is announced: the relative times below move on every tick and would be read out again. */}
      <p class="sr-only" aria-live="polite" aria-atomic="true" data-part="update-live">{liveWords(view())}</p>
      <Switch>
        <Match when={pick(view(), "up-to-date")}>
          {(v) => (
            <div class={GU_LINE}>
              <span class={GU_OKMARK} aria-hidden="true">✓</span>
              <span><b>{gs("card.upToDate")}</b> <span class="text-muted">{gs("card.checked", { ago: v().checked })}</span></span>
              <span class="flex-1" />
              <CheckNowButton />
            </div>
          )}
        </Match>
        <Match when={pick(view(), "not-checked")}>
          <div class={GU_LINE}>
            <span class="text-muted">{gs("card.notChecked")}</span>
            <span class="flex-1" />
            <CheckNowButton />
          </div>
        </Match>
        <Match when={pick(view(), "checking")}>
          <output class={GU_LINE}>
            <span class="ui-spinner-dot" aria-hidden="true" />
            <span>{gs("card.checking")}</span>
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

/** What the live region says of a state: it changes with the state, not with the clock. */
function liveWords(view: UpdateView): string {
  switch (view.kind) {
    case "available":
    case "downloading":
    case "ready":
      return gs(`update.live.${view.kind}`, { version: view.version });
    case "error":
    case "not-configured":
      return gs(`update.live.${view.kind}`, { message: view.message });
    default:
      return gs(`update.live.${view.kind}`);
  }
}

function AvailableState(props: { view: ViewOf<"available"> }) {
  return (
    <>
      <div class={GU_LINE}><span class={GU_NEW} aria-hidden="true" /><b>{gs("card.available", { version: props.view.version })}</b></div>
      <Notes notes={props.view.notes} />
      <div class="flex flex-wrap items-center gap-2">
        <Button size="large" tone="primary" data-action="update-download" disabled={busy()} onPress={() => void updates.download()}>
          {gs("card.download")}
        </Button>
        <LaterButton version={props.view.version} />
      </div>
      <p class="text-xs text-muted">{gs("card.downloadNote")}</p>
    </>
  );
}

function DownloadingState(props: { view: ViewOf<"downloading"> }) {
  return (
    <>
      <div class={GU_LINE}>
        <b>{gs("card.downloading", { version: props.view.version })}</b>
        <span class="text-muted">{gs("card.size", { size: props.view.size })}</span>
        <span class="flex-1" />
        <Button emphasis="low" data-action="update-cancel" disabled={busy()} onPress={() => void updates.cancel()}>
          {gs("card.cancel")}
        </Button>
      </div>
      <div
        class={props.view.percent === null ? PROG_IND : PROG}
        role="progressbar"
        aria-label={gs("card.downloadingLabel", { version: props.view.version })}
        aria-valuemin={0}
        aria-valuemax={props.view.percent === null ? undefined : 100}
        aria-valuenow={props.view.percent ?? undefined}
        aria-valuetext={props.view.size}
      >
        <i style={props.view.percent === null ? undefined : { "inline-size": `${props.view.percent}%` }} />
      </div>
      <p class="text-xs text-muted">
        {updates.state.installAfterDownload
          ? gs("card.thenInstalls")
          : gs("card.asksFirst")}
      </p>
    </>
  );
}

/** Ready to install: Install and restart opens the pre-flight, or the wait's line while it waits. */
function ReadyState(props: { view: ViewOf<"ready">; now: Accessor<number>; preflightOpen: boolean; onPreflight: (open: boolean) => void }) {
  return (
    <>
      <div class={GU_LINE}><span class={GU_NEW} aria-hidden="true" /><b>{gs("card.ready", { version: props.view.version })}</b></div>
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
              {updates.state.command === "install" ? gs("card.installing") : gs("card.install")}
            </Button>
            <LaterButton version={props.view.version} />
          </div>
        }
      >
        <WaitingLine />
      </Show>
      <p class="text-xs text-muted">{gs("card.installNote")}</p>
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
        {gs("card.cancel")}
      </Button>
    </output>
  );
}

function LaterButton(props: { version: string }) {
  return (
    <Button
      size="large"
      title={gs("card.laterTitle")}
      data-action="update-later"
      disabled={updates.state.laterVersion === props.version}
      onPress={() => { updates.later(props.version); }}
    >
      {gs("card.later")}
    </Button>
  );
}

function Notes(props: { notes: string | null }) {
  return (
    <Show when={hasMarkdown(props.notes) ? props.notes : null}>
      {(notes) => (
        <div class={GU_NEWS}>
          <span class="text-xs text-muted">{gs("card.news")}</span>
          {/* Release notes carry no images: none is listed, so none loads. */}
          {/* Papote's own news, not a plugin's: the shell's own write copies its code. */}
          <MarkdownView text={notes()} plugin="papote" look="news" copyCode={copyShownCode} />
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
