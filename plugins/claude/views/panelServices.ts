// The Claude panel's services column and its footer, drawn compact: one badge for the overall
// state beside the heading (none when all is well, a quiet green line instead), the services
// that are not operational as small rows with a dot in their state's colour, each open incident
// as one small quiet line cut with an ellipsis, and the status page and the Claude tab as two
// small quiet links on one line. Only `ui-*` components; the words come from strings.ts.

import { failure, loading, overallText, type Source } from "@papote/plugin/provider";
import { el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import type { StatusRead } from "../shared/types.ts";
import { STATUS_PAGE } from "./draw.ts";
import { httpsOnly, overallLook, serviceLook, troubled } from "./model.ts";
import type { Strings } from "./strings.ts";

type Status = StatusRead["status"];

/** The overall state: a quiet green line when all is well, else one badge in its state's colour. */
export function overallMark(st: Status, s: Strings): ElementNode {
  if (st.indicator === "none") return el("ui-text", { size: "small", tone: "success" }, [s.t("allOk")]);
  return el("ui-status", overallLook(st.indicator), [overallText(st.indicator, st.description, s.t("allOk"))]);
}

/**
 * A service that is not operational: a dot in its state's colour, its name, its state in quiet
 * words. The name is never cut: in a narrow column the row wraps, the state going under it.
 */
function serviceLine(x: Status["components"][number], s: Strings): ElementNode {
  const word = s.word("svc", x.status);
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-row", { gap: 2, align: "center" }, [
      el("ui-status-dot", { state: serviceLook(x.status).state, label: word }),
      el("ui-text", { size: "small" }, [x.name]),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [word]),
  ]);
}

/**
 * An open incident: one small line, its name cut with an ellipsis. With an address, a quiet link
 * that cuts itself (its whole name as its tooltip and accessible name); else quiet text.
 */
function incidentLine(i: Status["incidents"][number]): ElementNode {
  const url = httpsOnly(i.url);
  if (url) return el("ui-text", { size: "small" }, [el("ui-link", { href: url, emphasis: "low", truncate: true }, [i.name])]);
  return el("ui-text", { size: "small", emphasis: "low", truncate: true }, [i.name]);
}

/**
 * The services column: the heading with the overall badge beside it, the services that are not
 * operational, the open incidents. One column (`narrow`): the overall mark alone.
 */
export function servicesColumn(status: Source<StatusRead>, s: Strings, narrow: boolean): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("svcFailed", { reason: status.reason }));
  const st = status.value.status;
  if (narrow) return overallMark(st, s);
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  const heading = el("ui-heading", {}, [s.t("servicesHeading")]);
  const ok = st.indicator === "none";
  const parts: ElementNode[] = [
    ok ? heading : el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [heading, overallMark(st, s)]),
  ];
  if (ok) parts.push(overallMark(st, s));
  const bad = troubled(st.components);
  if (bad.length > 0) parts.push(el("ui-stack", { gap: 1 }, bad.map((x) => serviceLine(x, s))));
  if (st.incidents.length > 0) parts.push(el("ui-stack", { gap: 1 }, st.incidents.map(incidentLine)));
  return el("ui-stack", { gap: 2 }, parts);
}

/** The status page's address: the one the last read names, else status.claude.com. */
export function statusPageOf(status: Source<StatusRead>): string {
  return (status.state === "ok" ? httpsOnly(status.value.status.url) : null) ?? STATUS_PAGE;
}

/**
 * The footer: the status page and the Claude tab, two small links on one line, flush with the
 * column's edge (a button's inline padding would set them in from the heading and the rows).
 * Drawn again with the services, so the status page is the one the last read names.
 */
export function footer(s: Strings, statusPage: string): ElementNode {
  const link = (href: string, text: string) => el("ui-text", { size: "small" }, [el("ui-link", { href, emphasis: "low" }, [text])]);
  return el("ui-row", { gap: 3, wrap: true }, [link(statusPage, s.t("svcLink")), link(workspaceLink(["claude"]), s.t("openTab"))]);
}
