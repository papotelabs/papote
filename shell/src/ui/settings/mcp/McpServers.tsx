// Settings › Experimental › MCP servers (`/settings/experimental/mcp-servers[/add|/<link>]?ws=<ws>`;
// wiki: External MCP servers › The settings page; mockup mcp-links/servers.html,
// servers-empty.html), in the list only while the experimental flag `mcpServers` is on
// (SettingsView). For the whole Papote: `?ws` picks the workspace the switches act on. The list comes from the topic `mcpLinks`, held here
// for the list, the add form and a link's page alike, so each shows what the others changed.
// No plugin slot: the page decides what reaches agents and holds secrets, a trust surface (wiki:
// UI component guidelines, "Slots").

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createSignal } from "solid-js";
import { useMcpLinks } from "../../../state/mcpLinks";
import { followLink, mcpHref } from "../../../state/router";
import type { McpPage } from "../../../state/routes";
import { ButtonLink, Glyph } from "../../lib";
import { PAGE_HEAD, PAGE_TITLE, SETTINGS_MAIN } from "../look";
import { ScopeBadge } from "../SettingsHead";
import { RichText } from "../WithPart";
import { McpAdd } from "./McpAdd";
import { McpDetail } from "./McpDetail";
import { McpEmpty } from "./McpEmpty";
import { McpList } from "./McpList";
import { TopicStates, type LinksTopic } from "./McpTopicStates";
import { mcx } from "./mcpStrings";

/** The list's own page, `/settings/experimental/mcp-servers`, as the side list draws it. */
export function McpServersRoot(props: { snapshot: WorkspaceSnapshot }) {
  return <McpServers page={null} snapshot={props.snapshot} />;
}

export function McpServers(props: { page: McpPage | null; snapshot: WorkspaceSnapshot }) {
  // Try again drops the subscription and takes a new one.
  const [active, setActive] = createSignal(true);
  const topic: LinksTopic = {
    state: useMcpLinks(active),
    retry: () => { setActive(false); setActive(true); },
  };
  const linkPage = () => (props.page?.page === "link" ? props.page.link : null);
  return (
    <Switch fallback={<McpListPage topic={topic} snapshot={props.snapshot} />}>
      <Match when={props.page?.page === "add"}>
        <McpAdd snapshot={props.snapshot} taken={topic.state().data?.links.map((l) => l.id) ?? []} />
      </Match>
      <Match when={linkPage()} keyed>
        {(link) => <McpDetail link={link} topic={topic} snapshot={props.snapshot} />}
      </Match>
    </Switch>
  );
}

function McpListPage(props: { topic: LinksTopic; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const links = () => props.topic.state().data?.links;
  const addHref = () => mcpHref({ page: "add" }, slug());
  return (
    <div class={SETTINGS_MAIN} data-settings-page="mcp">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{mcx("page.title")}</h1>
          <ScopeBadge scope="all" title={mcx("page.scopeTitle")} />
          <Show when={(links()?.length ?? 0) > 0}>
            <ButtonLink class="ms-auto self-center" tone="primary" href={addHref()} data-action="mcp-add" onPress={(e) => { followLink(e, addHref()); }}>
              <Glyph name="plus" /> {mcx("page.add")}
            </ButtonLink>
          </Show>
        </div>
        <p>
          <RichText text={mcx("page.lead")} parts={{ pattern: () => <span class="font-mono">{"<server>.<tool>"}</span> }} />
        </p>
      </div>
      <TopicStates topic={props.topic} />
      <Show when={links()}>
        {(list) => (
          <Show when={list().length > 0} fallback={<McpEmpty addHref={addHref()} />}>
            <McpList links={list()} snapshot={props.snapshot} />
          </Show>
        )}
      </Show>
    </div>
  );
}
