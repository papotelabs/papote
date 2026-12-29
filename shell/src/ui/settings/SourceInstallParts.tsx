// The parts of a source's install view (mockup marketplace-install-source): the header, drawn from
// the listing while the package downloads and from its own plugin.json once read; the download
// under way; the refusal; and the Details column the source owns (version, source and its rank,
// signature, updates, the other sources that offer it).

import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import type { PlanSource } from "@bindings/PlanSource";
import type { PluginMark } from "@bindings/PluginMark";
import { For, Show, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { PAPOTE_BADGE, sourceName } from "../../state/marketRemote";
import { sourcesState } from "../../state/pluginSources";
import { remoteOf } from "../../state/remotePlugins";
import { formatDay, formatTime } from "../../state/format";
import { currentLocale } from "../../state/locale";
import { isSourceProblem } from "../../state/sourceInstall";
import { elidedFingerprint } from "../../state/sourceEdit";
import { ordinal, sourceRefusalWords, six, type RefusalWords } from "../../state/sourceInstallStrings";
import { Glyph } from "../lib";
import { NMETA } from "../look";
import { BADGE_NON } from "./look";
import { IF_ERR, IF_ERR_ICON, IF_FROM, IS_DL, IS_FP } from "./installLook";
import { InstallFromLink } from "./InstallFromLink";
import { BADGE_ACCENT, BADGE_CUSTOM } from "./marketLook";
import { PluginLogo } from "./PluginLogo";
import { ReviewedMark } from "./ReviewedMark";
import { SourceBadge } from "./SourceBadge";
import { mp } from "./storeStrings";
import { RichText } from "./WithPart";
import { MP_ACT, MP_BY, MP_CATNOTE, MP_DD, MP_DD_MONO, MP_DL, MP_DL_ROW, MP_DT, MP_FACTS, MP_HERO, MP_ID, MP_NAME, MP_SEC, MP_SEP, MP_SHORT, MP_SIDE } from "./storeLook";

const nameOf = (id: string) => sourceName(id, sourcesState.sources);

/** What the header shows: the listing's words while downloading, the package's once read. */
export interface HeroFacts {
  plugin: string;
  name: string;
  /**
   * The publisher this source's signed record names: the listing's while downloading, the plan's
   * once checked (never the package's plugin.json). Null once checked: "Publisher not verified".
   */
  publisher: string | null;
  category: string | null;
  version: string | null;
  license: string | null;
  api: number | null;
  published: number | null;
  description: string | null;
  logo: string | null;
  /** The manifest's `icon` once the package is read; none from a listing. */
  icon?: string;
  /** The manifest's `mark` once the package is read; none from a listing. */
  mark?: PluginMark;
  /** This source's signed record says Papote's team reviewed this version: the "Reviewed by Papote" mark. */
  reviewed?: boolean;
}

export function SourceHero(props: {
  facts: HeroFacts;
  source: string;
  /** The source's name as the plan gives it (PlanSource.name), the confirmation's; else the saved list's. */
  sourceName?: string;
  /** The button and the state line. */
  children: JSX.Element;
  /** The package is here and checked. */
  checked: boolean;
  /** It replaces a version installed from a file (row 202 D4): installing switches it. */
  switching: boolean;
}) {
  const published = () => {
    const at = props.facts.published;
    return at === null ? null : formatDay(at, currentLocale());
  };
  return (
    <header class={MP_HERO} aria-labelledby="mp-name" data-part="hero" data-checked={props.checked ? "true" : "false"}>
      <PluginLogo plugin={props.facts.plugin} name={props.facts.name} logo={null} src={props.facts.logo} icon={props.facts.icon} mark={props.facts.mark} size="lg" />
      <div class={MP_ID}>
        <h1 id="mp-name" class={MP_NAME}>{props.facts.name}</h1>
        <span class={MP_BY}>
          <Show
            when={props.facts.publisher}
            fallback={<Show when={props.checked}><span data-part="publisher">{six("publisher.unverified", { source: props.sourceName ?? nameOf(props.source) })}</span>{" "}</Show>}
          >
            {(p) => <>{mp("by", { publisher: p() })} </>}
          </Show>
          <Show when={props.facts.reviewed === true}><ReviewedMark /> </Show>
          <SourceBadge source={props.source} />
        </span>
        <div class={MP_FACTS}>
          <Show when={props.facts.category}>{(c) => <span class={BADGE_NON}>{c()}</span>}</Show>
          <Show when={props.facts.version}>{(v) => <span>{mp("version", { version: v() })}</span>}</Show>
          <Show when={props.facts.license}>{(l) => <><span class={MP_SEP} aria-hidden="true">·</span><span>{l()}</span></>}</Show>
          <Show when={props.facts.api}>{(a) => <><span class={MP_SEP} aria-hidden="true">·</span><span>{mp("details.api", { api: a() })}</span></>}</Show>
          <Show when={published()}>{(d) => <><span class={MP_SEP} aria-hidden="true">·</span><span>{six("facts.published", { date: d() })}</span></>}</Show>
        </div>
      </div>
      <div class={MP_ACT}>{props.children}</div>
      <Show when={props.facts.description}>{(d) => <p class={MP_SHORT}>{d()}</p>}</Show>
      <p class={IF_FROM} data-part="from">
        <span><Glyph name="package" /> <RichText text={six("from.line")} parts={{ source: () => <b>{nameOf(props.source)}</b> }} /></span>
        <Show when={props.checked}><span>{six("from.checked")}</span></Show>
        <Show when={props.switching}><span data-part="switch">{six("from.switch", { source: nameOf(props.source) })}</span></Show>
      </p>
    </header>
  );
}

/** The download under way: no progress is sent, so a line and what comes once it is here. */
export function Downloading(props: { name: string; version: string | null; source: string }) {
  const line = () =>
    props.version !== null
      ? six("dl.line", { name: props.name, version: props.version, source: nameOf(props.source) })
      : six("dl.lineAny", { name: props.name, source: nameOf(props.source) });
  return (
    <output class={IS_DL} data-part="downloading">
      <span><b>{line()}</b> {six("dl.checked")}</span>
      <span class="text-xs text-muted">{six("dl.note")}</span>
    </output>
  );
}

/** What refused a source's download, as the view and an add-plugin card say it. */
export interface Refused {
  name: string;
  source: string;
  refusal: InstallRefusalData | null;
  unknownSource: boolean;
  message: string;
}

/** A refusal in words: a heading, and the server's detail when there is one. */
export function refusedWords(r: Refused): RefusalWords {
  if (r.unknownSource) return { title: six("err.unknownSource", { source: r.source }), detail: null };
  if (r.refusal === null) return { title: six("err.failed", { name: r.name, message: r.message }), detail: null };
  // Since when the source has been unreachable, as its row says, as a time of day.
  const at = sourcesState.sources.find((s) => s.id === r.source)?.since ?? null;
  const since = at === null ? null : formatTime(at);
  return sourceRefusalWords(r.refusal, r.name, nameOf, since);
}

/** Why nothing was downloaded or installed, in the place of the view, with what can be done. */
export function SourceRefused(props: Refused & {
  /** Back to Marketplace, and Try again: drawn by the page. */
  children: JSX.Element;
}) {
  const words = () => refusedWords(props);
  return (
    <section class={IF_ERR} role="alert" aria-labelledby="is-err-h" data-refusal={props.unknownSource ? "unknown-source" : (props.refusal?.reason ?? "error")}>
      <Glyph name="triangle-alert" class={IF_ERR_ICON} />
      <h2 id="is-err-h">{words().title}</h2>
      <p class="text-sm">
        {six("err.nothing")}
        <Show when={isSourceProblem(props.refusal)}> {six("err.sourceProblem")}</Show>
      </p>
      <Show when={words().detail}>{(d) => <p class="text-xs text-muted [overflow-wrap:anywhere]" data-part="detail">{d()}</p>}</Show>
      {props.children}
      <InvestigateError
        surface="install"
        area="Install from a marketplace source"
        message={[words().title, words().detail].filter((t) => typeof t === "string" && t !== "").join("\n")}
        {...(props.refusal ? { details: { Refusal: props.refusal.reason } } : {})}
      />
    </section>
  );
}

/** The Details column: what the source says of the package, and who vouches for it. */
export function SourceDetails(props: {
  source: PlanSource;
  plugin: string;
  name: string;
  version: string;
  replaces: string | null;
  api: number;
  license: string | null;
  workspace: string;
}) {
  const rank = () => {
    const i = sourcesState.sources.filter((s) => !s.derived).findIndex((s) => s.id === props.source.id);
    return i < 0 ? null : ordinal(i + 1);
  };
  /** The other sources' offers of this plugin: the one listed first, then the others. */
  const others = () => {
    const r = remoteOf(props.plugin);
    if (r === null) return [];
    return [{ source: r.source, version: r.version }, ...r.offers].filter((o) => o.source !== props.source.id);
  };
  return (
    <aside class={MP_SIDE} aria-label={mp("details.title")}>
      <section class={MP_SEC} aria-labelledby="is-det-h" data-part="details">
        <h2 id="is-det-h">{mp("details.title")}</h2>
        <dl class={MP_DL}>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>{mp("details.version")}</dt>
            <dd class={MP_DD}>
              <b>{props.version}</b>
              <Show when={props.replaces}>{(r) => <span class={NMETA}> · {mp("details.replaces", { version: r() })}</span>}</Show>
              <span class={NMETA}> · {mp("details.api", { api: props.api })}</span>
            </dd>
          </div>
          <div class={MP_DL_ROW} data-part="source">
            <dt class={MP_DT}>{six("det.source")}</dt>
            <dd class={MP_DD}>
              {props.source.name}
              <Show when={rank()}>{(n) => <span class={NMETA}> · {six("det.rank", { rank: n() })}</span>}</Show>
            </dd>
          </div>
          <div class={MP_DL_ROW} data-part="signature">
            <dt class={MP_DT}>{six("det.signature")}</dt>
            <dd class={MP_DD}>
              <span class={IS_FP} title={props.source.keyFingerprint}>{six("det.key", { source: props.source.name, fingerprint: elidedFingerprint(props.source.keyFingerprint, 3) })}</span>
              <Show when={props.source.badge} fallback={<span class={NMETA}>{six("det.noBadge")}</span>}>
                {(b) => <span class={NMETA}>{six("det.grants")} <span class={b() === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM}>{b()}</span></span>}
              </Show>
            </dd>
          </div>
          <div class={MP_DL_ROW} data-part="updates">
            <dt class={MP_DT}>{six("det.updates")}</dt>
            <dd class={MP_DD}><span class="text-xs">{six("det.updatesFrom", { source: props.source.name })}</span></dd>
          </div>
          <Show when={others().length > 0}>
            <div class={MP_DL_ROW} data-part="also-in">
              <dt class={MP_DT}>{six("det.alsoIn")}</dt>
              <dd class={MP_DD}>
                <For each={others()}>
                  {(o) => (
                    <span class="block text-xs">
                      {nameOf(o.source)} {o.version}{" "}
                      <InstallFromLink source={o.source} plugin={props.plugin} name={props.name} workspace={props.workspace} />
                    </span>
                  )}
                </For>
              </dd>
            </div>
          </Show>
          <Show when={props.license}>{(l) => <div class={MP_DL_ROW}><dt class={MP_DT}>{mp("details.license")}</dt><dd class={MP_DD}>{l()}</dd></div>}</Show>
          <div class={MP_DL_ROW}><dt class={MP_DT}>{mp("details.id")}</dt><dd class={MP_DD_MONO}>{props.plugin}</dd></div>
        </dl>
        <p class={MP_CATNOTE}>{six("det.legend")}</p>
      </section>
    </aside>
  );
}
