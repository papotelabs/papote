// Remove… (mockup mcp-links/detail.html, `#rm-dialog`; wiki: "Remove…"): what goes with the link
// (it is turned off in every workspace, its saved sign-in and secrets are deleted) and what stays
// (past conversations keep their tool calls), then Cancel or Remove <name>.

import type { McpLinkView } from "@bindings/McpLinkView";
import { Show, createSignal, onCleanup } from "solid-js";
import { MALFORMED } from "../../../api/incomingWire";
import { RpcFailure, codes } from "../../../api/rpc";
import { InvestigateError } from "../../InvestigateButton";
import { listText } from "../../../state/catalog";
import { messageOf, workspaces } from "../../../state/client";
import { linkListed, removeLink } from "../../../state/mcpLinks";
import { currentAddress } from "../../../state/router";
import { TOAST_MAX_MS } from "../../../state/toastList";
import { toasts } from "../../../state/toasts";
import { Button, Dialog, Glyph } from "../../lib";
import { RichText } from "../WithPart";
import { mcpErrorText } from "./McpParts";
import { mcx } from "./mcpStrings";

/** The secrets' reference as the Secrets page lists it. */
export function secretReference(id: string): string {
  return `secret:mcp/${id}`;
}

/** What raises the toasts below. */
const TOAST_OWNER = {};

/**
 * The server's own internal error (-32603), the only answer a removal may give although the link
 * is removed (its secrets' removal saved but maybe not synced). Not a refusal (-32001, -32002), a
 * lost connection or a timeout (the client's -1, -2), nor an answer the shell could not read
 * (the client's -32603 with MALFORMED).
 */
function mayBeRemoved(err: unknown): boolean {
  return err instanceof RpcFailure && err.code === codes.internal && err.message !== MALFORMED;
}

/**
 * The words of such an answer once the dialog cannot say them (it went with the link's row or
 * page, or with Settings): a toast that outlives it, claiming the link removed only when the list
 * held says it is gone (`removed`).
 */
function toast(link: McpLinkView, message: string, removed: boolean): void {
  const text = mcx(removed ? "remove.unsure" : "remove.unknown", { name: link.name, message });
  toasts.pushView(TOAST_OWNER, `mcp-remove:${link.id}`, mcx("remove.toastFrom"), { text, tone: "warning", timeoutMs: TOAST_MAX_MS }, null);
}

export function McpRemove(props: { open: boolean; link: McpLinkView; onClose: () => void; onRemoved?: () => void }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Whether the error shown is such an answer (`mayBeRemoved`). */
  let shownMayBeRemoved = false;
  let gone = false;
  // Such an answer came before the list without the link, which now takes this dialog away: say it elsewhere.
  onCleanup(() => {
    gone = true;
    const shown = error();
    if (shown !== null && shownMayBeRemoved && linkListed(props.link.id) === false) toast(props.link, shown, true);
  });
  const names = () => props.link.on.map((slug) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug);
  const close = () => {
    if (busy()) return;
    setError(null);
    props.onClose();
  };
  const failed = (err: unknown, link: McpLinkView, from: string) => {
    const message = mcpErrorText(err, "", messageOf);
    const maybe = mayBeRemoved(err);
    const listed = linkListed(link.id);
    if (maybe && listed === false) {
      toast(link, message, true);
      if (!gone) props.onClose();
      // As after a removal, but only while the person is still where it was asked (the link's page
      // on its "not found" alert): never from a page they have left.
      if (!gone || currentAddress() === from) props.onRemoved?.();
    } else if (!gone) {
      shownMayBeRemoved = maybe;
      setError(message);
    } else if (maybe) {
      toast(link, message, false);
    }
  };
  const remove = async () => {
    if (busy()) return;
    const link = { ...props.link };
    const from = currentAddress();
    setBusy(true);
    setError(null);
    try {
      await removeLink(link.id);
      props.onClose();
      props.onRemoved?.();
    } catch (err) {
      failed(err, link, from);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} size="small" title={mcx("remove.title", { name: props.link.name })} onClose={close} data-dialog="mcp-remove">
      <ul class="m-0 flex flex-col gap-2 ps-5 text-sm">
        <li>
          <Show when={names().length > 0} fallback={mcx("remove.offNone")}>
            <RichText text={mcx("remove.off")} parts={{ workspaces: () => <b>{listText(names())}</b> }} />
          </Show>
        </li>
        <li>
          <RichText text={mcx("remove.secrets")} parts={{ reference: () => <span class="font-mono">{secretReference(props.link.id)}</span> }} />
        </li>
      </ul>
      <p class="m-0 text-xs text-muted">{mcx("remove.past")}</p>
      <Show when={error()}>
        {(m) => <><p class="m-0 text-xs text-bad-text" role="alert"><Glyph name="circle-alert" /> {m()}</p><InvestigateError surface="settings" area="MCP servers: remove a link" message={m()} details={{ Link: props.link.id }} /></>}
      </Show>
      <div class="flex justify-end gap-2">
        <Button emphasis="low" disabled={busy()} data-action="mcp-remove-cancel" onPress={close}>{mcx("remove.cancel")}</Button>
        <Button tone="danger" disabled={busy()} aria-busy={busy()} data-action="mcp-remove-confirm" onPress={() => void remove()}>
          {busy() ? mcx("remove.removing") : mcx("remove.confirm", { name: props.link.name })}
        </Button>
      </div>
    </Dialog>
  );
}
