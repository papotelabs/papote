// The parts of a plugin's store page under its header (mockup marketplace-plugin; wiki: Plugin
// anatomy › Store page): About, Dependencies, What it adds, Permissions, and the Details column.
// A part whose keys are absent is left out. Everything here is the plugin's plugin.json. The
// Details column is StoreDetails.tsx.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { Screenshot } from "@bindings/Screenshot";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { For, Match, Show, Switch, createMemo, type JSX } from "solid-js";
import { usePluginAsset } from "../../state/pluginDetails";
import { usePlugins } from "../../state/plugins";
import { queryParamOf } from "../../state/query";
import { followLink, marketplaceHref, searchParam, showAddedParam, storeHref } from "../../state/router";
import {
  MAX_NAMES,
  addRows,
  permissionRows,
  programRows,
  requirementNote,
  requirementState,
} from "../../state/storePage";
import { LARGE_WORDS, RUNS_AS_YOU, SANDBOX_LINE, backendOf, flagFor, programFlagsOf } from "../../state/sandboxLines";
import { rootNote, unmatched } from "../../state/unusable";
import { Loader } from "../brand/Loader";
import { CantStartLine, RootWarning } from "../plugins/UnusableNote";
import { MarkdownView } from "./MarkdownView";
import { RichText } from "./WithPart";
import { mp } from "./storeStrings";
import { TOOL_LINK } from "../dock/look";
import { Badge, ButtonLink, Glyph } from "../lib";
import { cx } from "../lib/native";
import { NMAIN, NMETA } from "../look";
import { BADGE_NON } from "./look";
import { PLABEL, PLABEL_BIG, PLABELS, SANDBOX_NOTE } from "../plugins/grantLook";
import { NoSandboxNote } from "../plugins/NoSandboxNote";
import { UiClaimsNote } from "../plugins/UiClaimsNote";
import { useGrantCodeCopy } from "../plugins/RemoteCopy";
import {
  BADGE_PROP,
  MP_ADD,
  MP_ADD_K,
  MP_ADD_NAME,
  MP_ADDS,
  MP_ADD_WIDE,
  MP_BAD,
  MP_CAPTION,
  MP_DEP,
  MP_DEP_ADDS,
  MP_DEP_END,
  MP_DEP_END_ICON,
  MP_DEP_ICON,
  MP_DEP_ID,
  MP_DEP_NAME,
  MP_DEP_NOTE_ADDS,
  MP_DEP_PLUG,
  MP_DEPS,
  MP_DGROUP,
  MP_DGROUP_H,
  MP_DLIST,
  MP_FIGURE,
  MP_H_NOTE,
  MP_KW,
  MP_KW_LABEL,
  MP_KW_LINK,
  MP_KW_LIST,
  MP_KW_TEXT,
  MP_NONE,
  MP_PERM,
  MP_PERM_ICON,
  MP_PERM_LEAD,
  MP_PERMS,
  MP_SEC,
  MP_SHOT,
  MP_SHOT_IMG,
  MP_SHOT_PH,
  MP_SHOTS,
  MP_SLOT,
  MP_VAL,
  MP_VAL_UNUSABLE,
  MP_VALS,
  MP_VER,
} from "./storeLook";

type P = { details: PluginDetails; workspace: string; workspaceName: string };

export function AboutSection(props: P) {
  const text = () => props.details.about ?? props.details.description;
  // The plugin's text: copied only through its grant in this workspace, so none before it is added.
  const copyCode = useGrantCodeCopy(() => ({ workspace: props.workspace, plugin: props.details.id }));
  return (
    <section class={MP_SEC} aria-labelledby="mp-about-h" data-part="about">
      <h2 id="mp-about-h">{mp("about.title")}</h2>
      <Show when={text().trim() !== ""} fallback={<p class={MP_NONE}>{mp("about.none")}</p>}>
        <MarkdownView text={text()} plugin={props.details.id} aboutImages={props.details.aboutImages} copyCode={copyCode()} />
      </Show>
      <Show when={props.details.screenshots.length > 0}>
        <h3>{mp("shots.title")}</h3>
        <ul class={MP_SHOTS} aria-label={mp("shots.title")}>
          <For each={props.details.screenshots}>{(s) => <Shot plugin={props.details.id} shot={s} />}</For>
        </ul>
      </Show>
      <Show when={props.details.keywords.length > 0}>
        <div class={MP_KW}>
          <span class={MP_KW_LABEL} id="mp-kw-l">{mp("keywords")}</span>
          <ul class={MP_KW_LIST} aria-labelledby="mp-kw-l">
            <For each={props.details.keywords}>{(k) => <KeywordChip keyword={k} workspace={props.workspace} />}</For>
          </ul>
        </div>
      </Show>
    </section>
  );
}

/**
 * A keyword: a link to the Marketplace searching for it (`?q=<keyword>`), a real `<a>` so a
 * keyboard and a modified click reach it. A keyword with nothing left once cleaned stays text.
 */
function KeywordChip(props: { keyword: string; workspace: string }) {
  const q = () => queryParamOf(props.keyword);
  return (
    <li>
      <Show when={q()} fallback={<span class={MP_KW_TEXT}>{props.keyword}</span>}>
        {(text) => {
          const href = () => marketplaceHref(props.workspace, text());
          return (
            <a
              class={MP_KW_LINK}
              href={href()}
              data-keyword={text()}
              aria-label={mp("keyword.search", { keyword: text() })}
              onClick={(e) => { followLink(e, href()); }}
            >
              {props.keyword}
            </a>
          );
        }}
      </Show>
    </li>
  );
}

function Shot(props: { plugin: string; shot: Screenshot }) {
  const asset = usePluginAsset(() => props.plugin, () => props.shot.path);
  return (
    <li class={MP_SHOT} data-screenshot={props.shot.path}>
      <figure class={MP_FIGURE}>
        <Switch
          fallback={<div class={MP_SHOT_PH} role="img" aria-label={mp("shots.missingLabel", { caption: props.shot.caption })}>{mp("shots.missing")}</div>}
        >
          <Match when={asset().status === "loading"}>
            <div class={MP_SHOT_PH} aria-busy="true"><Loader size={32} label={mp("shots.loading")} /></div>
          </Match>
          <Match when={(() => { const a = asset(); return a.status === "ready" ? a.url : null; })()}>
            {(src) => <img class={MP_SHOT_IMG} src={src()} alt={props.shot.caption} loading="lazy" decoding="async" />}
          </Match>
        </Switch>
        <Show when={props.shot.caption}><figcaption class={MP_CAPTION}>{props.shot.caption}</figcaption></Show>
      </figure>
    </li>
  );
}

/** A link to another plugin's store page, in the same workspace frame. */
function StoreLink(props: { plugin: string; workspace: string; label: string }) {
  const href = () => storeHref(props.plugin, props.workspace, searchParam(), showAddedParam());
  return <a class={TOOL_LINK} href={href()} onClick={(e) => { followLink(e, href()); }}>{props.label}</a>;
}

export function DependenciesSection(props: P) {
  const programs = createMemo(() => programRows(props.details.permissions.programs));
  const ordering = () => props.details.ordering.filter((o) => o.before.length + o.after.length + o.conflicts.length > 0 || o.priority !== undefined);
  const any = () => props.details.requires.length + props.details.requiredBy.length + ordering().length + programs().length > 0;
  // Whether a requirement is added to the workspace the page is opened in.
  const plugins = usePlugins(() => props.workspace);
  const addedHere = (id: string) => {
    const data = plugins().data;
    return data !== undefined && Object.hasOwn(data.plugins, id) && data.plugins[id]?.added != null;
  };
  return (
    <Show when={any()}>
      <section class={MP_SEC} aria-labelledby="mp-deps-h" data-part="dependencies">
        <h2 id="mp-deps-h">{mp("deps.title")} <span class={MP_H_NOTE}>{mp("deps.note", { workspace: props.workspaceName })}</span></h2>
        <div class={MP_DEPS}>
          <Show when={props.details.requires.length > 0}>
            <div class={MP_DGROUP} data-group="requires">
              <h3 class={MP_DGROUP_H}>{mp("deps.requires")}</h3>
              <ul class={MP_DLIST}>
                <For each={props.details.requires}>
                  {(r) => {
                    const state = () => requirementState(r, addedHere(r.plugin));
                    return (
                      <li class={state() === "would-add" ? MP_DEP_ADDS : MP_DEP} data-requires={r.plugin} data-state={state()}>
                        <div class={NMAIN}>
                          <b class={MP_DEP_NAME}>
                            <Show when={r.installed} fallback={<span>{r.name ?? r.plugin}</span>}>
                              <StoreLink plugin={r.plugin} workspace={props.workspace} label={r.name ?? r.plugin} />
                            </Show>
                            <span class={MP_DEP_ID}>{r.plugin}</span> <span class={MP_VER}>{r.range}</span>
                          </b>
                          <span class={state() === "would-add" ? MP_DEP_NOTE_ADDS : NMETA}>{requirementNote(r, addedHere(r.plugin), props.workspaceName)}</span>
                        </div>
                        <Switch>
                          <Match when={state() === "added"}><Badge tone="success" class={MP_DEP_END}>{mp("dep.added")}</Badge></Match>
                          <Match when={state() === "mismatch"}><Badge tone="danger" class={MP_DEP_END}>{mp("dep.mismatch")}</Badge></Match>
                          <Match when={state() === "missing"}><Badge tone="danger" class={MP_DEP_END}>{mp("dep.missing")}</Badge></Match>
                          <Match when={true}><span class={cx(BADGE_PROP, MP_DEP_END)}>{mp("dep.wouldAdd")}</span></Match>
                        </Switch>
                      </li>
                    );
                  }}
                </For>
              </ul>
            </div>
          </Show>
          <Show when={props.details.requiredBy.length > 0}>
            <div class={MP_DGROUP} data-group="required-by">
              <h3 class={MP_DGROUP_H}>{mp("deps.requiredBy")} <span class={MP_H_NOTE}>{mp("deps.requiredByNote")}</span></h3>
              <ul class={MP_DLIST}>
                <For each={props.details.requiredBy}>
                  {(d) => (
                    <li class={MP_DEP} data-required-by={d.plugin}>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}>{d.name} <span class={MP_DEP_ID}>{d.plugin}</span></b>
                        <span class={NMETA}>
                          <RichText
                            text={mp("dep.requiresThis")}
                            parts={{ plugin: () => <span class={MP_DEP_ID}>{props.details.id}</span>, range: () => <span class={MP_VER}>{d.range}</span> }}
                          />
                        </span>
                      </div>
                      <ButtonLink
                        class={MP_DEP_END}
                        href={storeHref(d.plugin, props.workspace, searchParam(), showAddedParam())}
                        aria-label={mp("dep.viewLabel", { name: d.name })}
                        onPress={(e) => { followLink(e, storeHref(d.plugin, props.workspace, searchParam(), showAddedParam())); }}
                      >
                        {mp("dep.view")}
                      </ButtonLink>
                    </li>
                  )}
                </For>
              </ul>
            </div>
          </Show>
          <Show when={ordering().length > 0}>
            <div class={MP_DGROUP} data-group="ordering">
              <h3 class={MP_DGROUP_H}>{mp("deps.ordering")}</h3>
              <ul class={MP_DLIST}>
                <For each={ordering()}>
                  {(o) => (
                    <li class={MP_DEP}>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}><span class={MP_DEP_ID}>{o.slot}</span><Show when={o.entry}>{(e) => <span class={MP_DEP_ID}>· {e()}</span>}</Show></b>
                        <span class={NMETA}>
                          <Show when={o.priority}>{(n) => <span>{mp("order.priority", { priority: n() })} </span>}</Show>
                          <Show when={o.before.length > 0}><span><Ids text={mp("order.before")} ids={o.before} /> </span></Show>
                          <Show when={o.after.length > 0}><span><Ids text={mp("order.after")} ids={o.after} /> </span></Show>
                          <Show when={o.conflicts.length > 0}><span class={MP_BAD}><Ids text={mp("order.conflicts")} ids={o.conflicts} /></span></Show>
                        </span>
                      </div>
                    </li>
                  )}
                </For>
              </ul>
            </div>
          </Show>
          <Show when={programs().length > 0}>
            <div class={MP_DGROUP} data-group="programs">
              <h3 class={MP_DGROUP_H}>{mp("deps.programs")}</h3>
              <ul class={MP_DLIST}>
                <For each={programs()}>
                  {(p) => (
                    <li class={MP_DEP_ICON}>
                      <span class={MP_DEP_PLUG} aria-hidden="true"><Glyph name="square-terminal" /></span>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}><span class={MP_DEP_ID}>{p.program}</span> <Show when={p.range}>{(r) => <span class={MP_VER}>{r()}</span>}</Show></b>
                        <span class={NMETA}>
                          {mp(p.always ? "program.always" : "program.optional")}
                        </span>
                      </div>
                      <span class={cx(BADGE_NON, MP_DEP_END_ICON)}>{mp(p.always ? "program.required" : "program.optionalTag")}</span>
                    </li>
                  )}
                </For>
              </ul>
            </div>
          </Show>
        </div>
      </section>
    </Show>
  );
}

export function AddsSection(props: P) {
  const rows = createMemo(() => addRows(props.details.adds));
  return (
    <Show when={rows().length > 0}>
      <section class={MP_SEC} aria-labelledby="mp-adds-h" data-part="adds">
        <h2 id="mp-adds-h">{mp("adds.title")}</h2>
        <ul class={MP_ADDS}>
          <For each={rows()}>
            {(r) => (
              <li class={r.wide ? MP_ADD_WIDE : MP_ADD} data-adds={r.key}>
                <span class={MP_ADD_K} aria-hidden="true"><Glyph name={r.icon} /></span>
                <div class={NMAIN}>
                  <b class={MP_ADD_NAME}>{r.title}</b>
                  <Show when={r.names.length > 0}>
                    <span class={MP_VALS}>
                      <For each={r.names.slice(0, MAX_NAMES)}>{(n) => <span class={MP_VAL}>{n}</span>}</For>
                      <Show when={r.names.length > MAX_NAMES}><span class={NMETA}>{mp("adds.more", { count: r.names.length - MAX_NAMES })}</span></Show>
                    </span>
                  </Show>
                  <span class={MP_SLOT}>{r.from}</span>
                </div>
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}

/**
 * `unusable`: the roots it cannot start with here, as the store page picks them (storePageUnusable);
 * `children`: drawn last in the section (the programs as detected in the workspace, StorePrograms).
 */
export function PermissionsSection(props: P & { unusable: readonly UnusableRoot[]; children?: JSX.Element }) {
  const rows = createMemo(() => permissionRows(props.details.permissions));
  const unusable = () => props.unusable;
  // The sandbox's lines, as GrantList draws them on the add card and the Add confirmation.
  const flags = createMemo(() => programFlagsOf(props.details.programFlags));
  // A root no files line shows (none should) is still named under the list.
  const extra = createMemo(() => unmatched(unusable(), rows().filter((r) => r.key.startsWith("files.")).flatMap((r) => r.values)));
  return (
    <section class={MP_SEC} aria-labelledby="mp-perm-h" data-part="permissions">
      <h2 id="mp-perm-h">{mp("perms.title")}</h2>
      <NoSandboxNote backend={backendOf(props.details.backend)} />
      <UiClaimsNote ui={props.details.ui} />
      <Show when={rows().length > 0 || backendOf(props.details.backend) === "native"} fallback={<p class={MP_NONE}>{mp("perms.none")}</p>}>
        <p class={MP_PERM_LEAD}><Glyph name="lock" /> {mp("perms.lead")}</p>
        <Show when={backendOf(props.details.backend) === "wasm"}>
          <p class={SANDBOX_NOTE} data-sandbox="wasm">
            <Glyph name="lock" /> <em>{SANDBOX_LINE}</em>
          </p>
        </Show>
        <ul class={MP_PERMS}>
          <For each={rows()}>
            {(r) => (
              <li class={MP_PERM} data-permission={r.key}>
                <Glyph name={r.icon} class={MP_PERM_ICON} />
                <div class={NMAIN}>
                  <b>{r.title}</b>
                  <span class={cx(NMETA, MP_VALS)}>
                    <For each={r.values}>
                      {(v) => {
                        const note = () => (r.key.startsWith("files.") ? rootNote(unusable(), v) : null);
                        const flag = () => (r.key.startsWith("programs.") ? flagFor(flags(), v) : null);
                        return (
                          <>
                            <span class={note() !== null ? MP_VAL_UNUSABLE : MP_VAL}>{v}</span>
                            <Show when={flag()}>
                              {(f) => (
                                <span class={PLABELS} data-program={f().name}>
                                  <span class={PLABEL}>{RUNS_AS_YOU}</span>
                                  <Show when={f().large}>
                                    {(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}
                                  </Show>
                                </span>
                              )}
                            </Show>
                            <Show when={note()}>{(n) => <RootWarning root={v} note={n()} workspace={props.workspace} />}</Show>
                          </>
                        );
                      }}
                    </For>
                  </span>
                  <Show when={r.note}>{(n) => <span class={NMETA}>{n()}</span>}</Show>
                </div>
              </li>
            )}
          </For>
        </ul>
        <CantStartLine plugin={props.details.id} name={props.details.name} unusable={unusable()} extra={extra()} />
      </Show>
      {props.children}
    </section>
  );
}

/** A sentence naming plugin ids (`before {plugins}`), the ids in code type. */
function Ids(props: { text: string; ids: readonly string[] }) {
  return <RichText text={props.text} parts={{ plugins: () => <span class={MP_DEP_ID}>{props.ids.join(", ")}</span> }} />;
}
