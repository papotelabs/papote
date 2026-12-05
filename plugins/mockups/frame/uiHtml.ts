// A `ui` mockup as HTML and CSS that look like Papote's own components (wiki: Mockups plugin › The
// `ui` kind), for the picture drawn wherever the components themselves cannot be: a Wiki page, a
// reply, a card. The Mockups tab draws the real components instead (views/live.ts).
//
// Pure: text in, text out, every piece of the mockup's text escaped. Icons are drawn as a few
// plain symbols (Lucide is not bundled); an icon with no symbol here is a small ring.

import type { UiElement } from "../shared/format.ts";
import type { Theme } from "./theme.ts";
import { Writer } from "./uiTags.ts";

export { escapeHtml, miniMarkdown } from "./uiParts.ts";

/** The look of the components, in the theme's colours. */
export function uiCss(t: Theme): string {
  const tones = (["primary", "success", "warning", "danger"] as const).map((n) => [n, n === "primary" ? t.accent : t[n]] as const);
  return `
.p-stack{display:flex;flex-direction:column;min-width:0}
.p-row{display:flex;flex-direction:row;min-width:0}
.p-divider{border-top:1px solid ${t.border};align-self:stretch}
.p-text{font-size:14px;line-height:1.45}
.p-h{font-weight:600;line-height:1.25;margin:0}
.p-h1{font-size:22px}.p-h2{font-size:18px}.p-h3{font-size:16px}.p-h4{font-size:14px}
.e-low{color:${t.muted}}.e-high{font-weight:600}
.s-small{font-size:12px}.s-large{font-size:16px}
${tones.map(([n, c]) => `.p-text.t-${n},.p-h.t-${n},.p-link.t-${n}{color:${c}}`).join("\n")}
.p-code{font-family:ui-monospace,Consolas,monospace;font-size:12.5px;background:${t.surface2};border-radius:4px;padding:1px 4px}
.p-ic{display:inline-block;min-width:1em;text-align:center;line-height:1}
.p-big{font-size:28px;color:${t.muted}}
.p-badge{display:inline-flex;align-items:center;gap:4px;font-size:11px;line-height:16px;padding:0 6px;border-radius:999px;background:${t.surface2};border:1px solid ${t.border};white-space:nowrap}
${tones.map(([n, c]) => `.p-badge.t-${n}{border-color:${c};color:${c}}`).join("\n")}
.p-chip{display:inline-flex;align-items:center;gap:4px;font-size:12px;line-height:18px;padding:1px 8px;border-radius:999px;border:1px solid ${t.border};background:${t.surface};white-space:nowrap}
.p-chip.p-on{background:${t.accentSoft};border-color:${t.accent}}.p-chip.p-dashed{border-style:dashed}.p-chip.p-mono{font-family:ui-monospace,Consolas,monospace}
.p-chip.t-primary{border-color:${t.accent}}.p-chip.t-warning{background:${t.warning};color:${t.surface}}.p-chip.t-danger{background:${t.danger};color:${t.surface}}.p-chip.t-success{background:${t.success};color:${t.surface}}
.p-caret{opacity:0.7;margin-left:4px}
.p-btn{display:inline-flex;align-items:center;justify-content:center;gap:6px;font-size:13px;font-weight:500;line-height:18px;padding:5px 12px;border-radius:6px;border:1px solid ${t.border};background:${t.surface};color:${t.text};white-space:nowrap}
.p-btn.t-primary{background:${t.accent};border-color:${t.accent};color:${t.onAccent}}
.p-btn.t-danger{color:${t.danger};border-color:${t.danger}}.p-btn.t-success{color:${t.success};border-color:${t.success}}.p-btn.t-warning{color:${t.warning};border-color:${t.warning}}
.p-btn.e-low{background:transparent;border-color:transparent}.p-btn.t-primary.e-low{color:${t.accent}}
.p-btn.s-small{font-size:12px;padding:2px 8px}.p-btn.s-large{font-size:15px;padding:8px 16px}
.p-icon-btn{width:28px;height:28px;padding:0}.p-icon-btn.s-small{width:22px;height:22px;padding:0}
.p-off{opacity:0.5}
.p-link{color:${t.accent};text-decoration:underline;text-underline-offset:2px}
.p-field{display:flex;flex-direction:column;gap:4px;min-width:0;flex:1 1 auto}
.p-label{font-size:12px;font-weight:500;color:${t.muted}}
.p-box{display:flex;align-items:center;gap:6px;border:1px solid ${t.border};border-radius:6px;padding:6px 8px;background:${t.surface};font-size:13px;min-height:18px}
.p-area{align-items:flex-start;white-space:pre-wrap}
.p-grow{flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.p-area .p-grow{white-space:pre-wrap}
.p-ph{color:${t.muted}}
.p-kbd{font-size:11px;border:1px solid ${t.border};border-radius:4px;padding:0 4px;color:${t.muted}}
.p-spin{width:14px;height:14px;border-radius:50%;border:2px solid ${t.border};border-top-color:${t.accent};display:inline-block}
.p-seg{display:inline-flex;border:1px solid ${t.border};border-radius:6px;overflow:hidden;font-size:13px}
.p-seg>span{padding:4px 10px;border-left:1px solid ${t.border}}.p-seg>span:first-child{border-left:0}
.p-seg>span.p-on{background:${t.accentSoft};font-weight:600}
.p-choice{display:flex;gap:8px;align-items:flex-start;font-size:13px}
.p-check{width:14px;height:14px;margin-top:2px;border:1px solid ${t.muted};border-radius:3px;display:inline-flex;align-items:center;justify-content:center;font-size:11px;line-height:1;color:${t.onAccent};flex:none}
.p-check.p-on{background:${t.accent};border-color:${t.accent}}
.p-radio{width:14px;height:14px;margin-top:2px;border:1px solid ${t.muted};border-radius:50%;flex:none;box-sizing:border-box}
.p-radio.p-on{border:4px solid ${t.accent}}
.p-switch{width:28px;height:16px;border-radius:8px;background:${t.border};flex:none;display:inline-flex;align-items:center;padding:2px;box-sizing:border-box;margin-top:1px}
.p-switch>span{width:12px;height:12px;border-radius:50%;background:#fff}
.p-switch.p-on{background:${t.accent};justify-content:flex-end}
.p-tabs{display:flex;border-bottom:1px solid ${t.border};gap:2px;font-size:13px}
.p-tab{display:inline-flex;align-items:center;gap:6px;padding:6px 12px;color:${t.muted};border-bottom:2px solid transparent;margin-bottom:-1px;white-space:nowrap}
.p-tab.p-on{color:${t.text};border-bottom-color:${t.accent};font-weight:500}.p-tab.p-preview{font-style:italic}
.p-dot{font-size:8px;color:${t.accent}}.p-x{opacity:0.6}
.p-rail{display:inline-flex;flex-direction:column;gap:4px;padding:4px;border-right:1px solid ${t.border};align-self:stretch}
.p-rail-h{flex-direction:row;border-right:0;border-top:1px solid ${t.border}}
.p-rail-item{position:relative;width:32px;height:32px;border-radius:6px;display:inline-flex;align-items:center;justify-content:center;color:${t.muted}}
.p-rail-h .p-rail-item{width:auto;padding:0 8px;gap:6px}
.p-rail-item.p-on{background:${t.accentSoft};color:${t.text}}
.p-rail-label{display:none;font-size:12px}.p-rail-h .p-rail-label{display:inline}
.p-rail-badge{position:absolute;top:-2px;right:-2px;font-size:9px;line-height:12px;padding:0 3px;border-radius:6px;background:${t.accent};color:${t.onAccent}}
${tones.map(([n, c]) => `.p-rail-badge.t-${n}{background:${c}}`).join("\n")}
.p-split{display:flex;min-height:120px;align-self:stretch}
.p-split-bar{flex:0 0 1px;background:${t.border};margin:0 4px}.p-split-col{margin:4px 0}
.p-md{font-size:14px;line-height:1.5}.p-md p{margin:0 0 8px}.p-md ul{margin:0 0 8px;padding-left:20px}
.p-grid{display:grid;min-width:0}
.p-panel{display:flex;flex-direction:column;border:1px solid ${t.border};border-radius:8px;background:${t.surface};overflow:hidden;min-width:0}
.p-panel.p-notice{padding:8px 12px;gap:4px}
${tones.map(([n, c]) => `.p-panel.t-${n}{border-color:${c};color:${c};background:${t.surface2}}`).join("\n")}
.p-panel.p-missing{border-style:dashed;background:transparent}
.p-scroll{max-height:384px;overflow:hidden;min-width:0}
.p-table{border-collapse:collapse;width:100%;font-size:13px}
.p-table th{text-align:left;font-weight:600;color:${t.muted};font-size:12px;padding:6px 8px;border-bottom:1px solid ${t.border}}
.p-table td{padding:6px 8px;border-bottom:1px solid ${t.border}}.p-table .p-end{text-align:right}
.p-progress{height:6px;border-radius:3px;background:${t.border};overflow:hidden;align-self:stretch}
.p-progress>span{display:block;height:100%;background:${t.accent}}
${tones.map(([n, c]) => `.p-progress.t-${n}>span{background:${c}}`).join("\n")}
.p-empty{display:flex;flex-direction:column;align-items:center;gap:6px;padding:32px 16px;text-align:center}
.p-avatar{display:inline-flex;align-items:center;justify-content:center;font-weight:600;color:${t.text};flex:none}
`;
}

/** A `ui` mockup's tree as the body of an HTML page. */
export function uiHtml(root: UiElement, t: Theme): string {
  return new Writer(t).element(root);
}
