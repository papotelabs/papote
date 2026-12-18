// Remove… (mockup mcp-links/detail.html, `#rm-dialog`; wiki: "Remove…"): what goes with the link
// (it is turned off in every workspace, its saved sign-in and secrets are deleted) and what stays
// (past conversations keep their tool calls), then Cancel or Remove <name>.

import type { McpLinkView } from "@bindings/McpLinkView";
import { Show, createSignal } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { listText } from "../../../state/catalog";
import { messageOf, workspaces } from "../../../state/client";
import { removeLink } from "../../../state/mcpLinks";
import { Button, Dialog, Glyph } from "../../lib";
import { RichText } from "../WithPart";
import { mcpErrorText } from "./McpParts";
import { mcx } from "./mcpStrings";

/** The secrets' reference as the Secrets page lists it. */
export function secretReference(id: string): string {
  return `secret:mcp/${id}`;
}

export function McpRemove(props: { open: boolean; link: McpLinkView; onClose: () => void; onRemoved?: () => void }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const names = () => props.link.on.map((slug) => workspaces.list.find((w) => w.slug === slug)?.name ?? slug);
  const close = () => {
    if (busy()) return;
    setError(null);
    props.onClose();
  };
  const remove = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await removeLink(props.link.id);
      props.onClose();
      props.onRemoved?.();
    } catch (err) {
      setError(mcpErrorText(err, "", messageOf));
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
