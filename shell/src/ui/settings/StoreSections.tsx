// The parts of a plugin's store page under its header (mockup marketplace-plugin; wiki: Plugin
// anatomy › Store page): About, Dependencies, What it adds, Permissions, and the Details column.
// A part whose keys are absent is left out. Everything here is the plugin's plugin.json.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { Screenshot } from "@bindings/Screenshot";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { For, Match, Show, Switch, createMemo, type JSX } from "solid-js";
import { LOCAL_SOURCE } from "../../state/marketplace";
import { usePluginAsset } from "../../state/pluginDetails";
import { usePlugins } from "../../state/plugins";
import { onExternalClick } from "../../state/external";
import { queryParamOf } from "../../state/query";
import { followLink, marketplaceHref, searchParam, showAddedParam, storeHref } from "../../state/router";
import {
  MAX_NAMES,
  addRows,
  permissionRows,
  programRows,
  requirementNote,
  requirementState,
  safeHttpsUrl,
} from "../../state/storePage";
import { LARGE_WORDS, RUNS_AS_YOU, SANDBOX_LINE, backendOf, flagFor, programFlagsOf } from "../../state/sandboxLines";
import { rootNote, unmatched } from "../../state/unusable";
import { Loader } from "../brand/Loader";
import { CantStartLine, RootWarning } from "../plugins/UnusableNote";
import { MarkdownView } from "./MarkdownView";
import { TOOL_LINK } from "../dock/look";
import { Badge, ButtonLink, Glyph } from "../lib";
import { cx } from "../lib/native";
import { NMAIN, NMETA } from "../look";
import { BADGE_NON } from "./look";
import { PLABEL, PLABEL_BIG, PLABELS, SANDBOX_NOTE } from "../plugins/grantLook";
import { NoSandboxNote } from "../plugins/NoSandboxNote";
import {
  BADGE_PROP,
  MP_ADD,
  MP_ADD_K,
  MP_ADD_NAME,
  MP_ADDS,
  MP_ADD_WIDE,
  MP_BAD,
  MP_CAPTION,
  MP_CATNOTE,
  MP_DD,
  MP_DD_MONO,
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
  MP_DL,
  MP_DL_ROW,
  MP_DLIST,
  MP_DT,
  MP_FIGURE,
  MP_H_NOTE,
  MP_KW,
  MP_KW_LABEL,
  MP_KW_LINK,
  MP_KW_LIST,
  MP_KW_TEXT,
  MP_LINK,
  MP_LINKS,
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
  MP_SIDE,
  MP_SLOT,
  MP_VAL,
  MP_VAL_UNUSABLE,
  MP_VALS,
  MP_VER,
  MP_WARN,
} from "./storeLook";

type P = { details: PluginDetails; workspace: string; workspaceName: string };

export function AboutSection(props: P) {
  const text = () => props.details.about ?? props.details.description;
  return (
    <section class={MP_SEC} aria-labelledby="mp-about-h" data-part="about">
      <h2 id="mp-about-h">About</h2>
      <Show when={text().trim() !== ""} fallback={<p class={MP_NONE}>No description.</p>}>
        <MarkdownView text={text()} plugin={props.details.id} aboutImages={props.details.aboutImages} />
      </Show>
      <Show when={props.details.screenshots.length > 0}>
        <h3>Screenshots</h3>
        <ul class={MP_SHOTS} aria-label="Screenshots">
          <For each={props.details.screenshots}>{(s) => <Shot plugin={props.details.id} shot={s} />}</For>
        </ul>
      </Show>
      <Show when={props.details.keywords.length > 0}>
        <div class={MP_KW}>
          <span class={MP_KW_LABEL} id="mp-kw-l">Keywords</span>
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
              aria-label={`Search the Marketplace for ${text()}`}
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
          fallback={<div class={MP_SHOT_PH} role="img" aria-label={`Screenshot not available: ${props.shot.caption}`}>Screenshot not available</div>}
        >
          <Match when={asset().status === "loading"}>
            <div class={MP_SHOT_PH} aria-busy="true"><Loader size={32} label="Loading the screenshot" /></div>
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
        <h2 id="mp-deps-h">Dependencies <span class={MP_H_NOTE}>checked against the plugins found in this Papote and added to {props.workspaceName}</span></h2>
        <div class={MP_DEPS}>
          <Show when={props.details.requires.length > 0}>
            <div class={MP_DGROUP} data-group="requires">
              <h3 class={MP_DGROUP_H}>Requires</h3>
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
                          <Match when={state() === "added"}><Badge tone="success" class={MP_DEP_END}>✓ added</Badge></Match>
                          <Match when={state() === "mismatch"}><Badge tone="danger" class={MP_DEP_END}>wrong version</Badge></Match>
                          <Match when={state() === "missing"}><Badge tone="danger" class={MP_DEP_END}>not found</Badge></Match>
                          <Match when={true}><span class={cx(BADGE_PROP, MP_DEP_END)}>would be added</span></Match>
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
              <h3 class={MP_DGROUP_H}>Required by <span class={MP_H_NOTE}>plugins found here</span></h3>
              <ul class={MP_DLIST}>
                <For each={props.details.requiredBy}>
                  {(d) => (
                    <li class={MP_DEP} data-required-by={d.plugin}>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}>{d.name} <span class={MP_DEP_ID}>{d.plugin}</span></b>
                        <span class={NMETA}>requires <span class={MP_DEP_ID}>{props.details.id}</span> <span class={MP_VER}>{d.range}</span></span>
                      </div>
                      <ButtonLink
                        class={MP_DEP_END}
                        href={storeHref(d.plugin, props.workspace, searchParam(), showAddedParam())}
                        aria-label={`View ${d.name}`}
                        onPress={(e) => { followLink(e, storeHref(d.plugin, props.workspace, searchParam(), showAddedParam())); }}
                      >
                        View
                      </ButtonLink>
                    </li>
                  )}
                </For>
              </ul>
            </div>
          </Show>
          <Show when={ordering().length > 0}>
            <div class={MP_DGROUP} data-group="ordering">
              <h3 class={MP_DGROUP_H}>Order and conflicts</h3>
              <ul class={MP_DLIST}>
                <For each={ordering()}>
                  {(o) => (
                    <li class={MP_DEP}>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}><span class={MP_DEP_ID}>{o.slot}</span><Show when={o.entry}>{(e) => <span class={MP_DEP_ID}>· {e()}</span>}</Show></b>
                        <span class={NMETA}>
                          <Show when={o.priority !== undefined}><span>priority {o.priority} </span></Show>
                          <Show when={o.before.length > 0}><span>before <span class={MP_DEP_ID}>{o.before.join(", ")}</span> </span></Show>
                          <Show when={o.after.length > 0}><span>after <span class={MP_DEP_ID}>{o.after.join(", ")}</span> </span></Show>
                          <Show when={o.conflicts.length > 0}><span class={MP_BAD}>conflicts with <span class={MP_DEP_ID}>{o.conflicts.join(", ")}</span></span></Show>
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
              <h3 class={MP_DGROUP_H}>Programs it needs</h3>
              <ul class={MP_DLIST}>
                <For each={programs()}>
                  {(p) => (
                    <li class={MP_DEP_ICON}>
                      <span class={MP_DEP_PLUG} aria-hidden="true"><Glyph name="square-terminal" /></span>
                      <div class={NMAIN}>
                        <b class={MP_DEP_NAME}><span class={MP_DEP_ID}>{p.program}</span> <Show when={p.range}>{(r) => <span class={MP_VER}>{r()}</span>}</Show></b>
                        <span class={NMETA}>
                          {p.always ? "Needed in every workspace." : "Used when the workspace uses it."} A program on this computer, not a plugin.
                        </span>
                      </div>
                      <Show when={!p.always} fallback={<span class={cx(BADGE_NON, MP_DEP_END_ICON)}>required</span>}><span class={cx(BADGE_NON, MP_DEP_END_ICON)}>optional</span></Show>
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
        <h2 id="mp-adds-h">What it adds</h2>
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
                      <Show when={r.names.length > MAX_NAMES}><span class={NMETA}>+{r.names.length - MAX_NAMES} more</span></Show>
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

/** `unusable`: the roots it cannot start with here, as the store page picks them (storePageUnusable). */
/** `children`: drawn last in the section (the programs as detected in the workspace, StorePrograms). */
export function PermissionsSection(props: P & { unusable: readonly UnusableRoot[]; children?: JSX.Element }) {
  const rows = createMemo(() => permissionRows(props.details.permissions));
  const unusable = () => props.unusable;
  // The sandbox's lines, as GrantList draws them on the add card and the Add confirmation.
  const flags = createMemo(() => programFlagsOf(props.details.programFlags));
  // A root no files line shows (none should) is still named under the list.
  const extra = createMemo(() => unmatched(unusable(), rows().filter((r) => r.key.startsWith("files.")).flatMap((r) => r.values)));
  return (
    <section class={MP_SEC} aria-labelledby="mp-perm-h" data-part="permissions">
      <h2 id="mp-perm-h">Permissions</h2>
      <NoSandboxNote backend={backendOf(props.details.backend)} />
      <Show when={rows().length > 0 || backendOf(props.details.backend) === "native"} fallback={<p class={MP_NONE}>None: it reads no file, runs no program and reaches no address.</p>}>
        <p class={MP_PERM_LEAD}><Glyph name="lock" /> Granted when it is added.</p>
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

const LINKS = [
  { key: "homepage", label: "Homepage", icon: "house" },
  { key: "repository", label: "Repository", icon: "file" },
  { key: "support", label: "Support", icon: "circle-help" },
] as const;

/** `source`: the Source row's content for an installed plugin; the local folder's when absent. */
/** `source`: the Source row's value (a local folder's by default); `sourceRows`: the rows its source owns after it. */
export function DetailsSection(props: P & { source?: JSX.Element; sourceRows?: JSX.Element }) {
  const links = createMemo(() =>
    LINKS.map((l) => ({ ...l, href: safeHttpsUrl(props.details[l.key]) })).filter((l): l is typeof l & { href: string } => l.href !== null),
  );
  return (
    <aside class={MP_SIDE} aria-label="Details">
      <section class={MP_SEC} aria-labelledby="mp-det-h" data-part="details">
        <h2 id="mp-det-h">Details</h2>
        <dl class={MP_DL}>
          <div class={MP_DL_ROW}><dt class={MP_DT}>Version</dt><dd class={MP_DD}><b>{props.details.version}</b> <span class={NMETA}>· plugin API {props.details.api}</span></dd></div>
          <Show when={props.details.releaseNotes}>
            {(notes) => (
              <div class={MP_DL_ROW} data-part="release-notes">
                <dt class={MP_DT}>What's new in {props.details.version}</dt>
                <dd class={MP_DD}><MarkdownView text={notes()} plugin={props.details.id} look="notes" /></dd>
              </div>
            )}
          </Show>
          <Show when={links().length > 0}>
            <div class={MP_DL_ROW}>
              <dt class={MP_DT}>Links</dt>
              <dd class={MP_LINKS}>
                <For each={links()}>
                  {(l) => (
                    <a
                      class={cx(TOOL_LINK, MP_LINK)}
                      href={l.href}
                      target="_blank"
                      rel="noopener noreferrer"
                      title={l.href}
                      data-link={l.key}
                      onClick={(e) => { onExternalClick(e, l.href); }}
                      onAuxClick={(e) => { onExternalClick(e, l.href); }}
                    >
                      <Glyph name={l.icon} />{l.label}
                    </a>
                  )}
                </For>
              </dd>
            </div>
          </Show>
          <Show when={props.details.license}>{(l) => <div class={MP_DL_ROW}><dt class={MP_DT}>License</dt><dd class={MP_DD}>{l()}</dd></div>}</Show>
          <div class={MP_DL_ROW} data-part="source">
            <dt class={MP_DT}>Source</dt>
            <dd class={MP_DD}>{props.source ?? <>{LOCAL_SOURCE.label} <span class={NMETA}>· unsigned</span></>}</dd>
          </div>
          {props.sourceRows}
          <div class={MP_DL_ROW}><dt class={MP_DT}>Id</dt><dd class={MP_DD_MONO}>{props.details.id}</dd></div>
        </dl>
        <p class={MP_CATNOTE}>Read from the local folder this Papote was started with; local folders are not signed, so it grants only the local origin.</p>
      </section>
      <Show when={props.details.warnings.length > 0}>
        <section class={MP_WARN} aria-labelledby="mp-warn-h" data-part="warnings">
          <h2 id="mp-warn-h"><Glyph name="triangle-alert" /> Dropped from its plugin.json</h2>
          <ul>
            <For each={props.details.warnings}>{(w) => <li>{w}</li>}</For>
          </ul>
          <p class="text-xs">The plugin still loads; these fields are left out of this page.</p>
        </section>
      </Show>
    </aside>
  );
}
