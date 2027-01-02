// The bridge of the Git family: `ui-commit-list`, `ui-blame` and `ui-conflict` read their node's
// props into the library (ui/lib/git). A commit pressed or arrowed to is sent as `select` with its
// `via` (Enter or a double-click: `activate`), a blame column's press as `select`, a conflict's
// choice as `change` with the text it makes (again, with `restored: true`, when kept choices are
// found for its text).

import { textOf } from "../../plugins/components";
import { Blame as LibBlame } from "../lib/git/Blame";
import { CommitList as LibCommitList } from "../lib/git/CommitList";
import { Conflict as LibConflict } from "../lib/git/Conflict";
import { blameRowsOf, commitsOf } from "../lib/git/gitModel";
import { flag, bind, keepOf, type Part } from "./remoteCtx";

export const CommitList: Part = (props) => (
  <LibCommitList
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    label={textOf(props.node.props.label) || "Commits"}
    commits={commitsOf(props.node.props.commits)}
    graph={flag(props.node.props.graph)}
    selected={textOf(props.node.props.selected) || undefined}
    empty={textOf(props.node.props.empty) || undefined}
    keep={keepOf(props.node)}
    data-node={props.node.id}
    onSelect={(hash, via) => { props.ctx.rt.event(props.node.id, "select", { hash, via }); }}
    onActivate={(hash) => { props.ctx.rt.event(props.node.id, "activate", { hash }); }}
  />
);

export const Blame: Part = (props) => (
  <LibBlame
    label={textOf(props.node.props.label) || "Blame"}
    text={typeof props.node.props.text === "string" ? props.node.props.text : ""}
    rows={blameRowsOf(props.node.props.rows)}
    selected={textOf(props.node.props.selected) || undefined}
    keep={keepOf(props.node)}
    data-node={props.node.id}
    onSelect={(hash, line) => { props.ctx.rt.event(props.node.id, "select", { hash, line }); }}
  />
);

/** A `useLabels` prop: three texts, or none. */
function useLabelsOf(value: unknown): [string, string, string] | undefined {
  if (!Array.isArray(value) || value.length !== 3 || !value.every((v) => typeof v === "string" && v !== "")) return undefined;
  const [a, b, c] = value as [string, string, string];
  return [a, b, c];
}

export const Conflict: Part = (props) => (
  <LibConflict
    label={textOf(props.node.props.label) || "Conflicts"}
    text={typeof props.node.props.text === "string" ? props.node.props.text : ""}
    oursLabel={textOf(props.node.props.oursLabel) || undefined}
    theirsLabel={textOf(props.node.props.theirsLabel) || undefined}
    useLabels={useLabelsOf(props.node.props.useLabels)}
    keep={keepOf(props.node)}
    data-node={props.node.id}
    onChange={(change) => { props.ctx.rt.event(props.node.id, "change", change); }}
  />
);
