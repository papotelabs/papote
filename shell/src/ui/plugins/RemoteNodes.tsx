// Draws a view's tree with the library (ui/lib): one bridge part per `ui-*` tag of the plugin
// contract. Each reads only its own node's fields from the store, so a `text` or `prop` record
// redraws one thing. Layout and text are here; controls, the tab strip and the overlays have
// their own files.

import { For, Show, createMemo, createSignal, lazy } from "solid-js";
import { Dynamic } from "solid-js/web";
import { replacementOf } from "../../plugins/takeover";
import type { ElementNode } from "../../plugins/tree";
import { activeTakeover } from "../../state/takeover";
import { PageView } from "./PageView";
import type { Align, Gap } from "@papote/plugin";
import { chipMaxWidthOf, chipMinWidthOf, justifyOf, padStepOf, textOf, toneOf } from "../../plugins/components";
import { Badge as LibBadge, Chip as LibChip, Code as LibCode, Divider, Heading as LibHeading, Row as LibRow, Spinner as LibSpinner, Stack as LibStack, Text as LibText, type HeadingLevel } from "../lib/layout";
import { Button, Checkbox, IconButton, Link, Segmented, Select, SwitchControl, TextArea, TextField, emphasisOf, sizeOf } from "./RemoteControls";
import { Listbox, RadioGroup, Rail, Splitter } from "./RemoteChoices";
import { Slot } from "./RemoteSlot";
import { RemoteLogNode } from "./RemoteLogNode";
import { RemoteTerminal } from "../../terminal/RemoteTerminal";
import { RemoteMarkdown } from "./RemoteMarkdown";
import { RemoteSvg } from "./RemoteSvg";
import { RemoteImage } from "./RemoteImage";
import { RemotePdf } from "./RemotePdf";
import { RemoteVideo } from "./RemoteVideo";
import { RemoteGraph } from "./RemoteGraph";
import { Dialog, Tooltip } from "./RemoteDialog";
import { Menu, Popover } from "./RemoteOverlays";
import { Tabs } from "./RemoteTabs";
import { List } from "./RemoteList";
import { FileDialog, PathField } from "./RemotePath";
import { Capture } from "./RemoteCapture";
import { CodeBlock, CopyButton } from "./RemoteCopy";
import { Browser } from "./RemoteBrowser";
import { RemoteFrame } from "./RemoteFrame";
import { Avatar, Empty, Panel, Progress, Scroll, Table } from "./RemoteDisplay";
import { Callout, Confirm, Disclosure, FormDialog } from "./RemoteFeedback";
import { Grid, GridHandle } from "./RemoteGrid";
import { Chart, Legend } from "./RemoteChart";
import { Gauge, Meter, Status, StatusDot, Time } from "./RemoteMeters";
import { Card, FileIcon, Findings, ItemList, Kv, Stat } from "./RemoteData";
import { Breadcrumb, PageHeader, PageToolbar, Picker, SplitButton, Toolbar } from "./RemoteNav";
import { Combobox, DateField, IconPicker, KvEditor, MultiPicker, NumberField, RangeSlider, Slider, TagInput, TimeField } from "./RemoteForms";
import { Blame, CommitList, Conflict } from "./RemoteGit";
import { RemoteAgentChip } from "./RemoteAgentChip";
import { NodeSwitch } from "./NodeSwitch";
import { anchorOf, bind, flag, scopeOf, type Ctx, type Part } from "./remoteCtx";
import { NodeAnchor } from "./NodeAnchor";
import { WandHosted } from "./NodeWand";

export type { Ctx } from "./remoteCtx";

// The editor and the diff view are large: loaded when a view first draws one, not with the first screen (the log's is in RemoteLogNode.tsx).
const CodeEditor = lazy(() => import("../../editor/CodeEditor").then((m) => ({ default: m.CodeEditor })));
const DiffView = lazy(() => import("../../editor/DiffView").then((m) => ({ default: m.DiffView })));

export function RemoteChildren(props: { ids: readonly string[]; ctx: Ctx }) {
  return <For each={props.ids}>{(id) => <RemoteNode id={id} ctx={props.ctx} />}</For>;
}

function RemoteNode(props: { id: string; ctx: Ctx }) {
  return (
    <NodeSwitch
      node={props.ctx.rt.tree.nodes[props.id]}
      text={(text) => <>{text.data}</>}
      element={(el) => <ReplacedOrOwn node={el} ctx={props.ctx} />}
    />
  );
}

/**
 * A node a power plugin draws instead (`ui.replace` of its `ui-<tag>`, wiki: Plugin sandbox › Changing the interface):
 * the plugin's page view, told `{ tag, props }` as its context and handing the node's events to
 * this view (`ctx.emit`). Its failure, or no replacement, draws the shell's own part.
 */
function ReplacedOrOwn(props: { node: ElementNode; ctx: Ctx }) {
  const replacement = createMemo(() => replacementOf(activeTakeover(), props.node.tag), null, {
    equals: (a, b) => a === b || (a !== null && b !== null && a.plugin === b.plugin && a.view === b.view && a.shadow === b.shadow),
  });
  const [failed, setFailed] = createSignal(false);
  // The shared `anchor` prop is marked here, once for every tag (NodeAnchor.tsx).
  const own = () => (
    <NodeAnchor anchor={anchorOf(props.ctx.plugin, props.node.tag, props.node.props.anchor)}>
      <Dynamic component={partFor(props.node.tag)} node={props.node} ctx={props.ctx} />
    </NodeAnchor>
  );
  return (
    <Show when={!failed() && replacement()} keyed fallback={own()}>
      {(r) => (
        <PageView
          workspace={activeTakeover().workspace ?? ""}
          plugin={r.plugin}
          pluginName={r.pluginName}
          path={r.view}
          viewId={r.target}
          slot="ui.replace"
          context={{ tag: props.node.tag, props: props.node.props }}
          shadow={r.shadow}
          emit={(name, payload) => { props.ctx.rt.event(props.node.id, name, payload); }}
          onFailed={() => setFailed(true)}
        />
      )}
    </Show>
  );
}

/** A gap step as the contract types it; the library reads anything else as its default. */
const gap = (value: unknown) => value as Gap | undefined;

/** `start`, `center` or `end`, or none. */
function alignOf(value: unknown): Align | undefined {
  const a = textOf(value);
  return a === "start" || a === "center" || a === "end" ? a : undefined;
}

const Stack: Part = (props) => (
  <LibStack
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    data-node={props.node.id}
    data-key-scope={scopeOf(props.ctx, props.node.props.scope)}
    gap={gap(props.node.props.gap)}
    align={alignOf(props.node.props.align)}
    pad={padStepOf(props.node.props.pad)}
    padInline={padStepOf(props.node.props.padInline)}
    padBlock={padStepOf(props.node.props.padBlock)}
  >
    <WandHosted ctx={props.ctx} menu={props.node.props.menu} menuContext={props.node.props.menuContext} wandSlot={props.node.props.wandSlot}>
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </WandHosted>
  </LibStack>
);

const Row: Part = (props) => (
  <LibRow
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    data-node={props.node.id}
    data-key-scope={scopeOf(props.ctx, props.node.props.scope)}
    gap={gap(props.node.props.gap)}
    align={alignOf(props.node.props.align)}
    justify={justifyOf(props.node.props.justify)}
    wrap={flag(props.node.props.wrap)}
    grow={flag(props.node.props.grow)}
    pad={padStepOf(props.node.props.pad)}
    padInline={padStepOf(props.node.props.padInline)}
    padBlock={padStepOf(props.node.props.padBlock)}
  >
    <WandHosted ctx={props.ctx} menu={props.node.props.menu} menuContext={props.node.props.menuContext} wandSlot={props.node.props.wandSlot}>
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </WandHosted>
  </LibRow>
);

const Text: Part = (props) => (
  <LibText tone={toneOf(props.node.props.tone)} size={sizeOf(props.node.props.size)} emphasis={emphasisOf(props.node.props.emphasis)} truncate={flag(props.node.props.truncate)}>
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibText>
);

const Heading: Part = (props) => {
  const level = (): HeadingLevel => {
    const n = Number(props.node.props.level ?? 2);
    return Math.min(6, Math.max(1, (Number.isInteger(n) ? n : 2) + props.ctx.headingOffset)) as HeadingLevel;
  };
  return (
    <LibHeading level={level()} tone={toneOf(props.node.props.tone)}>
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </LibHeading>
  );
};

const Code: Part = (props) => (
  <LibCode><RemoteChildren ids={props.node.children} ctx={props.ctx} /></LibCode>
);

const Badge: Part = (props) => (
  <LibBadge tone={toneOf(props.node.props.tone)} icon={textOf(props.node.props.icon) || undefined} mark={flag(props.node.props.mark)}>
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibBadge>
);

const Chip: Part = (props) => {
  const selected = () => props.node.props.selected;
  return (
    <LibChip
      tone={toneOf(props.node.props.tone)}
      icon={textOf(props.node.props.icon) || undefined}
      selected={typeof selected() === "boolean" ? selected() === true : undefined}
      disabled={flag(props.node.props.disabled)}
      caret={flag(props.node.props.caret)}
      size={sizeOf(props.node.props.size)}
      label={textOf(props.node.props.label) || undefined}
      mono={flag(props.node.props.mono)}
      dashed={flag(props.node.props.dashed)}
      join={props.node.props.join === "start" || props.node.props.join === "end" ? props.node.props.join : undefined}
      maxWidth={chipMaxWidthOf(props.node.props.maxWidth)}
      minWidth={chipMinWidthOf(props.node.props.minWidth)}
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      data-node={props.node.id}
      onPress={props.ctx.rt.tree.listens(props.node.id, "press") ? () => { props.ctx.rt.event(props.node.id, "press"); } : undefined}
    >
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </LibChip>
  );
};

const Spinner: Part = (props) => <LibSpinner label={textOf(props.node.props.label) || undefined} />;

/**
 * Drawn by its parent, never alone: a `ui-tab` by its `ui-tabs`, a `ui-list-item` by its list, a `ui-menu-item` by its
 * `ui-menu`, a `ui-rail-item` by its `ui-rail`, a `ui-grid-cell` by its `ui-grid`, a `ui-table-row` by its `ui-table`
 * (the receiver refuses them anywhere else). An unknown tag is refused too.
 */
const Nothing: Part = () => null;

let parts: Record<string, Part> | null = null;

/** The drawing of each tag, made on first use, so the part files' imports of this one resolve first. */
function partFor(tag: string): Part {
  parts ??= {
    "ui-stack": Stack,
    "ui-row": Row,
    "ui-divider": Divider,
    "ui-text": Text,
    "ui-heading": Heading,
    "ui-code": Code,
    "ui-badge": Badge,
    "ui-chip": Chip,
    "ui-button": Button,
    "ui-icon-button": IconButton,
    "ui-link": Link,
    "ui-text-field": TextField,
    "ui-text-area": TextArea,
    "ui-spinner": Spinner,
    "ui-select": Select,
    "ui-segmented": Segmented,
    "ui-checkbox": Checkbox,
    "ui-radio-group": RadioGroup,
    "ui-listbox": Listbox,
    "ui-switch": SwitchControl,
    "ui-tabs": Tabs,
    "ui-menu": Menu,
    "ui-popover": Popover,
    "ui-dialog": Dialog,
    "ui-rail": Rail,
    "ui-splitter": Splitter,
    "ui-tooltip": Tooltip,
    "ui-slot": Slot,
    "ui-code-editor": CodeEditor,
    "ui-diff": DiffView,
    "ui-log": RemoteLogNode,
    "ui-terminal": RemoteTerminal,
    "ui-markdown": RemoteMarkdown,
    "ui-svg": RemoteSvg,
    "ui-image": RemoteImage,
    "ui-pdf": RemotePdf,
    "ui-video": RemoteVideo,
    "ui-graph": RemoteGraph,
    "ui-list": List,
    "ui-tree": List,
    "ui-path-field": PathField,
    "ui-file-dialog": FileDialog,
    "ui-capture": Capture,
    "ui-copy-button": CopyButton,
    "ui-code-block": CodeBlock,
    "ui-browser": Browser,
    "ui-frame": RemoteFrame,
    "ui-grid": Grid,
    "ui-grid-handle": GridHandle,
    "ui-panel": Panel,
    "ui-scroll": Scroll,
    "ui-table": Table,
    "ui-kv": Kv,
    "ui-stat": Stat,
    "ui-card": Card,
    "ui-findings": Findings,
    "ui-file-icon": FileIcon,
    "ui-item-list": ItemList,
    "ui-progress": Progress,
    "ui-meter": Meter,
    "ui-gauge": Gauge,
    "ui-status-dot": StatusDot,
    "ui-status": Status,
    "ui-time": Time,
    "ui-empty": Empty,
    "ui-avatar": Avatar,
    "ui-callout": Callout,
    "ui-confirm": Confirm,
    "ui-form-dialog": FormDialog,
    "ui-disclosure": Disclosure,
    "ui-chart": Chart,
    "ui-legend": Legend,
    "ui-breadcrumb": Breadcrumb,
    "ui-toolbar": Toolbar,
    "ui-page-header": PageHeader,
    "ui-page-toolbar": PageToolbar,
    "ui-split-button": SplitButton,
    "ui-picker": Picker,
    "ui-slider": Slider,
    "ui-range-slider": RangeSlider,
    "ui-number-field": NumberField,
    "ui-combobox": Combobox,
    "ui-multi-picker": MultiPicker,
    "ui-tag-input": TagInput,
    "ui-kv-editor": KvEditor,
    "ui-date-field": DateField,
    "ui-time-field": TimeField,
    "ui-icon-picker": IconPicker,
    "ui-agent-chip": RemoteAgentChip,
    "ui-commit-list": CommitList,
    "ui-blame": Blame,
    "ui-conflict": Conflict,
  };
  return Object.hasOwn(parts, tag) ? (parts[tag] ?? Nothing) : Nothing;
}

/** Every tag this registry draws (RemoteData.tsx's control and plain tags are checked against it). */
export function drawnTags(): string[] {
  partFor("");
  return Object.keys(parts ?? {});
}
