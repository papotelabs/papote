// One link in Settings › MCP servers (mockup mcp-links/servers.html, `.mc-row`): its mark, name and
// id, status, address, host (with "your computer" or "your network" for a confirmed local
// address), authentication and tool count; then what the status asks for (Sign in, Set token…,
// Test), the **On in <workspace>** switch, Open and a menu (Edit, Test, Sign in again, Remove…).
// The reason of a failing or signed-out link is a line under it; a running OAuth sign-in waits
// there, with Cancel (McpSignIn.tsx).

import type { McpLinkView } from "@bindings/McpLinkView";
import { Match, Show, Switch, createSignal, createUniqueId } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { messageOf } from "../../../state/client";
import { hostOf, localKindOf, mcpRefusalOf, statusReason } from "../../../state/mcpLinkRules";
import { checkLink, enableLink } from "../../../state/mcpLinks";
import { followLink, mcpHref, navigate } from "../../../state/router";
import { formatTime } from "./mcpTime";
import { Button, ButtonLink, Glyph, IconButton, Menu, MenuItem, SwitchControl } from "../../lib";
import { NMAIN } from "../../look";
import { MCP_EDIT_ANCHOR } from "./McpEdit";
import { McpRemove } from "./McpRemove";
import { LinkMark, StatusChip, authWords, mcpErrorText } from "./McpParts";
import { SignInError, SignInWaiting, signIns, startSignIn } from "./McpSignIn";
import { ON_LABEL, ROW, ROW_ACTS, ROW_META, ROW_NAME, ROW_SEP, ROW_URL, ROW_WIDE, WARN, WARN_BAD } from "./look";
import { mcx, mcxCount } from "./mcpStrings";

/** The host, with where a confirmed local address is. */
export function hostLine(link: McpLinkView): string {
  const host = hostOf(link.url);
  if (link.localAddress === null) return host;
  return localKindOf(link.localAddress) === "loopback" ? mcx("local.loopback", { host }) : mcx("local.private", { host });
}

/** The tool count, with why they are not offered when they are not. */
function toolsLine(link: McpLinkView): string {
  const n = link.tools.length;
  if (link.status.state === "needsSignIn") return mcxCount("tools.notOffered", n);
  if (link.status.state === "failing") return mcxCount("tools.failing", n);
  return mcxCount("tools", n);
}

export function McpRow(props: { link: McpLinkView; workspace: string; workspaceName: string }) {
  const id = createUniqueId();
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [menuButton, setMenuButton] = createSignal<HTMLButtonElement>();
  const [removing, setRemoving] = createSignal(false);
  const [busy, setBusy] = createSignal<"test" | "switch" | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [clash, setClash] = createSignal(false);

  const on = () => props.link.on.includes(props.workspace);
  const oauth = () => props.link.auth === "oauth";
  const detailHref = () => mcpHref({ page: "link", link: props.link.id }, props.workspace);
  const editHref = () => `${detailHref()}#${MCP_EDIT_ANCHOR}`;
  const reason = () => statusReason(props.link.status);
  const signingIn = () => signIns.running(props.link.id);
  const signIn = () => { startSignIn(props.link, props.workspaceName); };

  const run = async (kind: "test" | "switch", call: () => Promise<unknown>) => {
    if (busy() !== null) return;
    setBusy(kind);
    setError(null);
    try {
      await call();
      if (kind === "switch") setClash(false);
    } catch (err) {
      if (kind === "switch" && mcpRefusalOf(err)?.reason === "plugin-clash") setClash(true);
      setError(mcpErrorText(err, props.workspaceName, messageOf));
    } finally {
      setBusy(null);
    }
  };
  const test = () => {
    const link = props.link.id;
    void run("test", () => checkLink(link));
  };
  const toggle = (next: boolean) => {
    const [ws, link] = [props.workspace, props.link.id];
    void run("switch", () => enableLink(ws, link, next));
  };

  return (
    <li class={ROW} data-mcp-link={props.link.id} data-link-state={props.link.status.state}>
      <LinkMark id={props.link.id} name={props.link.name} />
      <div class={NMAIN}>
        <div class={ROW_NAME}>
          <b id={`${id}-name`}>{props.link.name}</b>
          <span class="font-mono text-xs text-muted">{props.link.id}</span>
          <StatusChip status={props.link.status} clash={clash()} />
        </div>
        <span class={ROW_URL}>{props.link.url}</span>
        <div class={ROW_META}>
          <span>{hostLine(props.link)}</span>
          <span class={ROW_SEP} aria-hidden="true">·</span>
          <span>{authWords(props.link.auth, props.link.headerName)}</span>
          <span class={ROW_SEP} aria-hidden="true">·</span>
          <span>{toolsLine(props.link)}</span>
        </div>
      </div>
      <div class={ROW_ACTS}>
        <Switch>
          <Match when={props.link.status.state === "needsSignIn" && oauth()}>
            <Button tone="primary" disabled={signingIn()} aria-busy={signingIn()} aria-describedby={`${id}-name`} data-action="mcp-sign-in" onPress={signIn}>{mcx("row.signIn")}</Button>
          </Match>
          <Match when={props.link.status.state === "needsSignIn"}>
            <ButtonLink tone="primary" href={editHref()} data-action="mcp-set-token" onPress={(e) => { followLink(e, editHref()); }}>{mcx("row.setToken")}</ButtonLink>
          </Match>
          <Match when={props.link.status.state === "failing" || props.link.status.state === "unchecked"}>
            <Button icon="refresh-cw" disabled={busy() !== null} aria-busy={busy() === "test"} aria-describedby={`${id}-name`} data-action="mcp-test" onPress={test}>
              {busy() === "test" ? mcx("row.testing") : mcx("row.test")}
            </Button>
          </Match>
        </Switch>
        <span class={ON_LABEL}>
          <SwitchControl
            checked={on()}
            label={mcx("row.onLabel", { name: props.link.name, workspace: props.workspaceName })}
            labelHidden
            disabled={busy() !== null}
            data-action="mcp-enable"
            onChange={toggle}
          />
          <span aria-hidden="true">{mcx("row.onIn", { workspace: props.workspaceName })}</span>
        </span>
        <ButtonLink href={detailHref()} aria-describedby={`${id}-name`} data-action="mcp-open" onPress={(e) => { followLink(e, detailHref()); }}>
          {mcx("row.open")} <Glyph name="chevron-right" />
        </ButtonLink>
        <IconButton
          ref={setMenuButton}
          icon="ellipsis"
          label={mcx("row.menu", { name: props.link.name })}
          aria-haspopup="menu"
          aria-expanded={menuOpen()}
          data-action="mcp-menu"
          onPress={() => setMenuOpen(!menuOpen())}
        />
        <Menu open={menuOpen()} anchor={menuButton()} label={mcx("row.menu", { name: props.link.name })} onClose={() => setMenuOpen(false)}>
          <MenuItem label={mcx("row.edit")} icon="pencil" data-action="mcp-edit" onSelect={() => { navigate(editHref()); }} />
          <MenuItem label={mcx("row.test")} icon="refresh-cw" disabled={busy() !== null} data-action="mcp-test" onSelect={test} />
          <Show when={oauth()}>
            <MenuItem label={mcx("row.signInAgain")} icon="external-link" disabled={signingIn()} data-action="mcp-sign-in" onSelect={signIn} />
          </Show>
          <MenuItem label={mcx("row.remove")} icon="trash-2" danger data-action="mcp-remove" onSelect={() => setRemoving(true)} />
        </Menu>
      </div>
      <Show when={reason() !== null && !signingIn() ? reason() : null}>
        {(r) => (
          <p class={`${ROW_WIDE} m-0 ${props.link.status.state === "failing" ? WARN_BAD : WARN}`} data-link-reason="">
            <Glyph name="triangle-alert" />
            <span>
              <Show when={props.link.status.state === "failing"} fallback={mcx("row.needsSignIn", { reason: r() })}>
                <Show when={props.link.checkedAt} fallback={mcx("row.failingNever", { reason: r() })}>
                  {(at) => <>{mcx("row.failing", { reason: r(), when: formatTime(at()) })}</>}
                </Show>
              </Show>
            </span>
          </p>
        )}
      </Show>
      <SignInWaiting link={props.link} text={mcx("signIn.waitingShort")} class={ROW_WIDE} />
      <SignInError link={props.link.id} class={ROW_WIDE} />
      <Show when={error()}>
        {(m) => <><p class={`${ROW_WIDE} m-0 text-xs text-bad-text`} role="alert"><Glyph name="circle-alert" /> {m()}</p><InvestigateError class={`${ROW_WIDE} inline-flex flex-wrap items-center gap-2`} surface="settings" area="MCP servers: list" message={m()} details={{ Link: props.link.id }} /></>}
      </Show>
      <McpRemove open={removing()} link={props.link} onClose={() => setRemoving(false)} />
    </li>
  );
}
