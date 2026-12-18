// Above the Marketplace's cards, one notice per enabled source with a problem (wiki: Updates and
// distribution › Fetching, states and what the person sees; mockup settings-marketplace
// `.mk-warn`): unreachable (since when) and expired (on which date) in the pending colours, refused
// in the error colour and never worded as unreachable; each says what is still listed and links
// to Advanced › Sources. Then, when the listing itself could not be read, that.

import type { SourceView } from "@bindings/SourceView";
import { For, Match, Show, Switch } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { problemOf, problemSources } from "../../state/marketRemote";
import { mx } from "../../state/marketStrings";
import { sourcesState } from "../../state/pluginSources";
import { loadRemote, remoteState } from "../../state/remotePlugins";
import { dateText, sinceText } from "../../state/sourceRows";
import { Button, Glyph } from "../lib";
import { NOTICE_BAD } from "../look";
import { MK_WARN, MK_WARN_BAD, MK_WARN_LINK } from "./marketLook";
import { createNow } from "./now";

export function SourceNotices(props: { onOpenSources: () => void }) {
  const problems = () => problemSources(sourcesState.sources);
  // "Unreachable for 2 min" moves on while the page is open.
  const now = createNow();
  const listError = () => (remoteState.load.status === "error" ? remoteState.load.message : null);
  return (
    <>
      <For each={problems()}>{(view) => <Notice view={view} now={now()} onOpenSources={props.onOpenSources} />}</For>
      <Show when={listError()}>
        {(message) => (
          <div class={NOTICE_BAD} role="alert" data-view-error="remote-list">
            {mx("notice.listFailed", { message: message() })}{" "}
            <Button emphasis="low" onPress={() => { void loadRemote(); }}>{mx("notice.retry")}</Button>
            <InvestigateError surface="install" area="Marketplace: remote list" message={mx("notice.listFailed", { message: message() })} />
          </div>
        )}
      </Show>
    </>
  );
}

function Notice(props: { view: SourceView; now: number; onOpenSources: () => void }) {
  const name = () => props.view.name;
  const since = () => props.view.since;
  const link = () => (
    <Button emphasis="low" class={MK_WARN_LINK} aria-controls="advanced" data-action="open-sources" onPress={() => { props.onOpenSources(); }}>
      {mx("notice.link")}
    </Button>
  );
  return (
    <Switch>
      <Match when={problemOf(props.view) === "unreachable"}>
        <output class={MK_WARN} data-source-problem="unreachable" data-source={props.view.id}>
          <Glyph name="triangle-alert" />
          <span>
            <b>
              {(() => { const s = since(); return s === null ? mx("notice.unreachable.lead", { name: name() }) : mx("notice.unreachableSince.lead", { name: name(), since: sinceText(s, props.now) }); })()}
            </b>
            {mx("notice.unreachable.rest")}
          </span>
          {link()}
        </output>
      </Match>
      <Match when={problemOf(props.view) === "expired"}>
        <output class={MK_WARN} data-source-problem="expired" data-source={props.view.id}>
          <Glyph name="clock" />
          <span>
            <b>
              {(() => { const s = since(); return s === null ? mx("notice.expired.lead", { name: name() }) : mx("notice.expiredOn.lead", { name: name(), date: dateText(s, props.now) }); })()}
            </b>
            {mx("notice.expired.rest")}
          </span>
          {link()}
        </output>
      </Match>
      <Match when={problemOf(props.view) === "untrusted"}>
        <div class={MK_WARN_BAD} role="alert" data-source-problem="untrusted" data-source={props.view.id}>
          <Glyph name="lock" />
          <span>
            <b>{mx("notice.untrusted.lead", { name: name() })}</b>
            {mx("notice.untrusted.rest")}
          </span>
          {link()}
        </div>
      </Match>
    </Switch>
  );
}
