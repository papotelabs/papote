// Add an MCP server (`/settings/mcp/add`; mockup mcp-links/add.html; wiki: "Add a server"): the
// fields, Test, the tools it lends with a switch each (all on), the workspaces to turn it on in,
// then Add, offered only once a Test with the fields as they are connected. OAuth has no Test:
// Add saves it with no tool, needing sign-in, and its page offers Sign in. The workspace the
// page is shown in is ticked to start with. The secret stays in its field and goes with each
// request; nothing is saved before Add.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Show, untrack } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { messageOf, workspaces } from "../../../state/client";
import { createMcpAddFlow } from "../../../state/mcpAddFlow";
import { addLink, enableLink, testDraft } from "../../../state/mcpLinks";
import { followLink, mcpHref, navigate } from "../../../state/router";
import { askUnlock } from "../../../state/unlockPrompt";
import { Breadcrumb, Button, ButtonLink, Checkbox, Glyph } from "../../lib";
import { CARD, PAGE_HEAD, SETTINGS_MAIN } from "../look";
import { DraftForm } from "./DraftForm";
import { lockedOpensPrompt } from "./McpParts";
import { FOOT, HEAD_ROW, WS_PICK } from "./look";
import { mcx } from "./mcpStrings";
import { TestOutcome } from "./TestOutcome";

export function McpAdd(props: { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const flow = createMcpAddFlow({
    test: testDraft,
    add: addLink,
    enable: enableLink,
    locked: (error) => lockedOpensPrompt(error, props.snapshot.workspace.name),
    messageOf,
  }, untrack(() => props.snapshot.workspace.slug));
  const s = flow.state;
  let secretEl: HTMLInputElement | undefined;
  const secret = () => secretEl?.value ?? "";
  const listHref = () => mcpHref(null, slug());
  const confirm = () => (s.test.kind === "confirm" ? s.test.local : null);

  const add = async () => {
    const link = await flow.add(secret());
    if (link !== null) navigate(mcpHref({ page: "link", link: link.id }, slug()));
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="mcp-add">
      <div class={`${PAGE_HEAD} flex flex-col gap-2`}>
        <Breadcrumb
          label={mcx("crumbs.label")}
          items={[{ key: "list", label: mcx("page.title") }, { key: "add", label: mcx("add.crumb") }]}
          onSelect={() => { navigate(listHref()); }}
        />
        <h1>{mcx("add.title")}</h1>
        <p>{mcx("add.lead")}</p>
      </div>

      <DraftForm
        fields={s.fields}
        errors={s.errors}
        onField={flow.setField}
        editing={false}
        secretField={(el) => { secretEl = el; }}
        onSecretInput={flow.secretChanged}
        saved={null}
        secretRequired={false}
        onUnlock={() => { askUnlock({ workspace: props.snapshot.workspace.name }); }}
        confirm={confirm()}
        disabled={s.busy !== null}
      />

      <section class={CARD} aria-labelledby="mcp-test-h" data-mcp-form="test">
        <div class={HEAD_ROW}>
          <h2 id="mcp-test-h" class="me-auto">{mcx("add.test")}</h2>
          <Show when={!flow.addsUntested()}>
            <Button icon="refresh-cw" disabled={s.busy !== null} aria-busy={s.busy === "test"} data-action="mcp-draft-test" onPress={() => void flow.test(secret())}>
              {s.busy === "test" ? mcx("add.testing") : mcx("add.test")}
            </Button>
          </Show>
        </div>
        <Show
          when={!flow.addsUntested()}
          fallback={<p class="m-0 text-sm text-muted" data-test-outcome="oauth">{mcx("add.testIdleOauth")}</p>}
        >
          <TestOutcome test={s.test} link={s.fields.id} ticked={(name) => s.ticked[name] === true} onTick={flow.tick} disabled={s.busy !== null} />
        </Show>
      </section>

      <Show when={(s.test.kind === "connected" || flow.addsUntested()) && workspaces.list.length > 0}>
        <section class={CARD} aria-labelledby="mcp-ws-h" data-mcp-form="workspaces">
          <div>
            <h2 id="mcp-ws-h">{mcx("add.workspaces")}</h2>
            <p class="m-0 text-xs text-muted">{mcx("add.workspacesLead")}</p>
          </div>
          <fieldset class={WS_PICK} aria-labelledby="mcp-ws-h">
            <For each={workspaces.list}>
              {(w) => (
                <Checkbox
                  label={w.name}
                  checked={s.workspaces.includes(w.slug)}
                  disabled={s.busy !== null}
                  data-workspace={w.slug}
                  onChange={(on) => { flow.pickWorkspace(w.slug, on); }}
                />
              )}
            </For>
          </fieldset>
        </section>
      </Show>

      <Show when={s.errors.form}>
        {(m) => <><p class="m-0 text-sm text-bad-text" role="alert" data-view-error="mcp-add"><Glyph name="circle-alert" /> {m()}</p><InvestigateError surface="settings" area="MCP servers: add a link" message={m()} /></>}
      </Show>

      <div class={FOOT}>
        <ButtonLink emphasis="low" href={listHref()} data-action="mcp-add-cancel" onPress={(e) => { followLink(e, listHref()); }}>{mcx("add.cancel")}</ButtonLink>
        <Button
          tone="primary"
          disabled={!flow.canAdd()}
          title={flow.canAdd() || s.busy !== null ? undefined : mcx("add.testFirst")}
          aria-busy={s.busy === "add"}
          data-action="mcp-add-save"
          onPress={() => void add()}
        >
          {s.busy === "add" ? mcx("add.adding") : mcx("add.add")}
        </Button>
      </div>
    </div>
  );
}
