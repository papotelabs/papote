// A link's page (`/settings/mcp/<link>`; mockup mcp-links/detail.html): its head (mark, name,
// status, address, Test, Sign in or Sign in again, Remove…), what its status asks of the person
// ("Not signed in yet" with Sign in, the reason with Sign in again, a running sign-in with Cancel), the
// connection's facts, the workspaces it is on in with a switch each, its tools, and Edit. The link
// is read from the topic, so a change made elsewhere shows here at once; a link removed meanwhile
// says so with a way back. Edit comes back open when it was left half typed (mcpKept.ts).

import type { McpLinkView } from "@bindings/McpLinkView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Show, createEffect, createSignal, on, untrack } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { messageOf, workspaces } from "../../../state/client";
import { statusReason } from "../../../state/mcpLinkRules";
import { checkLink, enableLink } from "../../../state/mcpLinks";
import { followLink, fragment, mcpHref, navigate } from "../../../state/router";
import { Button, Glyph, SwitchControl } from "../../lib";
import { SettingsCrumbs } from "../SettingsCrumbs";
import { NMAIN, NOTICE_BAD } from "../../look";
import { RichText } from "../WithPart";
import { CARD, SETTINGS_MAIN } from "../look";
import { SX_FACTS } from "../../secrets/look";
import { MCP_EDIT_ANCHOR, McpEdit, savedSecret } from "./McpEdit";
import { mcpEditDraft } from "./mcpKept";
import { LinkMark, StatusChip, authWords, mcpErrorText } from "./McpParts";
import { SignInError, SignInWaiting, signIns, startSignIn } from "./McpSignIn";
import { McpRemove, secretReference } from "./McpRemove";
import { hostLine } from "./McpRow";
import { McpToolRows } from "./McpToolRows";
import { TopicStates, type LinksTopic } from "./McpTopicStates";
import { protocolWords } from "./TestOutcome";
import { DETAIL_HEAD, DETAIL_TITLE, HEAD_ROW, ROW_URL, WARN, WARN_BAD, WS_LIST, WS_ROW } from "./look";
import { formatTime } from "./mcpTime";
import { mcx } from "./mcpStrings";

export function McpDetail(props: { link: string; topic: LinksTopic; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const listHref = () => mcpHref(null, slug());
  const found = () => props.topic.state().data?.links.find((l) => l.id === props.link);
  const loaded = () => props.topic.state().data !== undefined;
  // The link is gone: what was typed in its Edit form goes too.
  createEffect(() => { if (loaded() && found() === undefined && mcpEditDraft.get("link") === props.link) mcpEditDraft.clear(); });
  return (
    <div class={SETTINGS_MAIN} data-settings-page="mcp-link" data-mcp-link-page={props.link}>
      <SettingsCrumbs label={mcx("crumbs.label")} trail={[{ label: mcx("page.title"), href: listHref() }]} here={found()?.name ?? props.link} />
      <TopicStates topic={props.topic} />
      <Show when={loaded() && found() === undefined}>
        <div class={NOTICE_BAD} role="alert" data-view-error="mcp-link">
          {mcx("detail.missing", { id: props.link })}{" "}
          <a href={listHref()} onClick={(e) => { followLink(e, listHref()); }}>{mcx("detail.back")}</a>
        </div>
      </Show>
      <Show when={found()}>
        {(link) => <LinkPage link={link()} snapshot={props.snapshot} onRemoved={() => { navigate(listHref()); }} />}
      </Show>
    </div>
  );
}

function LinkPage(props: { link: McpLinkView; snapshot: WorkspaceSnapshot; onRemoved: () => void }) {
  const wsName = () => props.snapshot.workspace.name;
  const [busy, setBusy] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [removing, setRemoving] = createSignal(false);
  // Edit left half typed on this link comes back open (mcpKept.ts).
  const [editing, setEditing] = createSignal(untrack(() => mcpEditDraft.get("link") === props.link.id));
  // The row's Edit and Set token… lead here with `#mcp-edit`: Edit opens.
  createEffect(on(fragment, (f) => { if (f === MCP_EDIT_ANCHOR) setEditing(true); }));

  const run = async (key: string, call: () => Promise<unknown>, workspace: string = wsName()) => {
    if (busy() !== null) return;
    setBusy(key);
    setError(null);
    try {
      await call();
    } catch (err) {
      setError(mcpErrorText(err, workspace, messageOf));
    } finally {
      setBusy(null);
    }
  };
  const reason = () => statusReason(props.link.status);
  const oauth = () => props.link.auth === "oauth";
  const needsSignIn = () => oauth() && props.link.status.state === "needsSignIn";
  // Just added with OAuth: never checked, so never signed in.
  const neverSignedIn = () => needsSignIn() && props.link.checkedAt === null;
  const checkedText = () => {
    if (props.link.checkedAt !== null) return formatTime(props.link.checkedAt);
    return mcx(neverSignedIn() ? "detail.neverSignedIn" : "detail.never");
  };
  const signingIn = () => signIns.running(props.link.id);
  const signIn = () => { startSignIn(props.link, wsName()); };
  const secretWord = () => {
    const s = savedSecret(props.link);
    if (s === null) return null;
    if (s === "locked") return mcx("detail.secretLocked");
    return s === "set" ? mcx("detail.secretSet") : mcx("detail.secretUnset");
  };

  return (
    <>
      <div class={DETAIL_HEAD}>
        <LinkMark id={props.link.id} name={props.link.name} large />
        <div class={DETAIL_TITLE}>
          <div class="flex flex-wrap items-center gap-2">
            <h1>{props.link.name}</h1>
            <StatusChip status={props.link.status} />
          </div>
          <span class={ROW_URL}>{props.link.url}</span>
        </div>
        <Button icon="refresh-cw" disabled={busy() !== null} aria-busy={busy() === "test"} data-action="mcp-test" onPress={() => { const id = props.link.id; void run("test", () => checkLink(id)); }}>
          {busy() === "test" ? mcx("row.testing") : mcx("row.test")}
        </Button>
        <Show when={oauth()}>
          <Button
            icon="external-link"
            {...(needsSignIn() ? { tone: "primary" as const } : {})}
            disabled={signingIn()}
            aria-busy={signingIn()}
            data-action="mcp-sign-in"
            onPress={signIn}
          >
            {neverSignedIn() ? mcx("row.signIn") : mcx("row.signInAgain")}
          </Button>
        </Show>
        <Button tone="danger" icon="trash-2" data-action="mcp-remove" onPress={() => setRemoving(true)}>{mcx("row.remove")}</Button>
      </div>

      <SignInWaiting link={props.link} text={mcx("signIn.waitingPage", { name: props.link.name })} />
      <Show when={!signingIn() && neverSignedIn()}>
        <div class={WARN} id="not-signed-in" data-link-reason="not-signed-in">
          <Glyph name="circle-alert" />
          <span class="flex-1"><RichText text={mcx("signIn.notYetBody")} parts={{ lead: () => <b>{mcx("signIn.notYet")}</b> }} /></span>
          <Button size="small" tone="primary" data-action="mcp-sign-in-banner" onPress={signIn}>{mcx("row.signIn")}</Button>
        </div>
      </Show>
      <Show when={!signingIn() && !neverSignedIn() ? reason() : null}>
        {(r) => (
          <div class={props.link.status.state === "failing" ? WARN_BAD : WARN} data-link-reason="">
            <Glyph name="triangle-alert" /><span class="flex-1">{r()}</span>
            <Show when={needsSignIn()}>
              <Button size="small" tone="primary" data-action="mcp-sign-in-banner" onPress={signIn}>{mcx("row.signInAgain")}</Button>
            </Show>
          </div>
        )}
      </Show>
      <SignInError link={props.link.id} />
      <Show when={error()}>
        {(m) => <><p class="m-0 text-sm text-bad-text" role="alert"><Glyph name="circle-alert" /> {m()}</p><InvestigateError surface="settings" area="MCP servers: link page" message={m()} details={{ Link: props.link.id }} /></>}
      </Show>

      <section class={CARD} aria-labelledby="mcp-conn-h" data-mcp-section="connection">
        <div class={HEAD_ROW}>
          <h2 id="mcp-conn-h" class="me-auto">{mcx("detail.connection")}</h2>
          <Show when={!editing()}>
            <Button icon="pencil" data-action="mcp-edit" onPress={() => setEditing(true)}>{mcx("detail.edit")}</Button>
          </Show>
        </div>
        <dl class={SX_FACTS}>
          <div><dt>{mcx("detail.factId")}</dt><dd class="font-mono">{props.link.id}</dd></div>
          <div><dt>{mcx("detail.factAuth")}</dt><dd>{authWords(props.link.auth, props.link.headerName)}</dd></div>
          <Show when={secretWord()}>
            {(w) => <div><dt>{mcx("detail.factKept")}</dt><dd><span class="font-mono">{secretReference(props.link.id)}</span> ({w()})</dd></div>}
          </Show>
          <Show when={props.link.protocol}>
            {(p) => <div><dt>{mcx("detail.factServer")}</dt><dd>{protocolWords(p())}</dd></div>}
          </Show>
          <Show when={props.link.localAddress}>
            {(a) => <div><dt>{mcx("detail.factLocal")}</dt><dd>{hostLine(props.link)} <span class="font-mono">({a()})</span></dd></div>}
          </Show>
          <div><dt>{mcx("detail.factChecked")}</dt><dd>{checkedText()}</dd></div>
          <div><dt>{mcx("detail.factTimeout")}</dt><dd>{mcx("detail.seconds", { seconds: props.link.callTimeoutSeconds })}</dd></div>
        </dl>
      </section>

      <Show when={editing()}>
        <McpEdit link={props.link} workspaceName={wsName()} onDone={() => setEditing(false)} />
      </Show>

      <section class={CARD} aria-labelledby="mcp-ws-h" data-mcp-section="workspaces">
        <div>
          <h2 id="mcp-ws-h">{mcx("detail.workspaces")}</h2>
          <p class="m-0 text-xs text-muted">{mcx("detail.workspacesLead")}</p>
        </div>
        <ul class={WS_LIST} aria-labelledby="mcp-ws-h">
          <For each={workspaces.list}>
            {(w) => {
              const isOn = () => props.link.on.includes(w.slug);
              return (
                <li class={WS_ROW} data-workspace={w.slug}>
                  <div class={NMAIN}><b>{w.name}</b><span class="text-xs text-muted">{isOn() ? mcx("detail.wsOn") : mcx("detail.wsOff")}</span></div>
                  <SwitchControl
                    checked={isOn()}
                    label={mcx("detail.inWs", { name: props.link.name, workspace: w.name })}
                    labelHidden
                    disabled={busy() !== null}
                    data-action="mcp-enable"
                    onChange={(next) => { const id = props.link.id; void run(`ws:${w.slug}`, () => enableLink(w.slug, id, next), w.name); }}
                  />
                </li>
              );
            }}
          </For>
        </ul>
      </section>

      <McpToolRows link={props.link} notSignedIn={needsSignIn() && props.link.tools.length === 0} />

      <Show when={props.link.faults.length > 0}>
        <div class={WARN} data-link-faults="">
          <Glyph name="triangle-alert" />
          <div>
            <p class="m-0">{mcx("detail.faults")}</p>
            <ul class="m-0 ps-4">
              <For each={props.link.faults}>{(fault) => <li>{fault}</li>}</For>
            </ul>
          </div>
        </div>
      </Show>

      <McpRemove open={removing()} link={props.link} onClose={() => setRemoving(false)} onRemoved={props.onRemoved} />
    </>
  );
}
