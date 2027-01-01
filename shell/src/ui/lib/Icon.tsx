// The library's icons, for plugin views and the shell alike: any Lucide name, its older names too,
// drawn in currentColor (wiki: Plugin manifest, "Icons and logo"). The names in use so far are
// drawn here, at once, and a few of the shell's own that are not Lucide's (`wand`, `tools`); any
// other comes from the whole library, its own chunk loaded on first use (lucide/). An unknown
// name, or a plugin's own SVG path (not served yet), draws a neutral placeholder.

import { Show, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import { GLYPH, ICON, SICO } from "./look";
import { cx } from "./native";
import { Placeholder, drawable, drawingFor } from "./lucide/draw";
import { WandGlyph } from "./wandIcon";
import { PLUGIN_ICON_DRAWINGS } from "./pluginIcons";
import { ROLE_ICON_DRAWINGS } from "./roleIcons";
import { SHELL_ICONS } from "./shellIcons";
import { ZOOM_ICONS } from "./zoomIcons";
import { STATUS_ICONS } from "./statusIcons";
import { FILE_ICONS } from "./fileIcons";
import { FORM_ICONS } from "./formIcons";
import { LOG_ICONS } from "./logIcons";
import { LINK_ICONS } from "./linkIcons";
import { SETTINGS_ICONS } from "./settingsIcons";
import { MONITOR_ICONS } from "./monitorIcons";
import { PLUGIN_VIEW_ICONS } from "./pluginViewIcons";

const ICONS: Record<string, () => JSX.Element> = {
  dices: () => (
    <>
      <rect width="12" height="12" x="2" y="10" rx="2" ry="2" />
      <path d="m17.92 14 3.5-3.5a2.24 2.24 0 0 0 0-3l-5-4.92a2.24 2.24 0 0 0-3 0L10 6" />
      <path d="M6 18h.01" /><path d="M10 14h.01" /><path d="M15 6h.01" /><path d="M18 9h.01" />
    </>
  ),
  "refresh-cw": () => (
    <>
      <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" /><path d="M21 3v5h-5" />
      <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" /><path d="M8 16H3v5" />
    </>
  ),
  "circle-alert": () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="M12 8v4" /><path d="M12 16h.01" />
    </>
  ),
  info: () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="M12 16v-4" /><path d="M12 8h.01" />
    </>
  ),
  check: () => <path d="M20 6 9 17l-5-5" />,
  brush: () => <path d="m11 10 3 3M6.5 21A3.5 3.5 0 1 0 3 17.5a2.62 2.62 0 0 1-.708 1.792A1 1 0 0 0 3 21zM9.969 17.6 21.37 6.238a1 1 0 0 0-1.607-1.577L8.4 14.03" />,
  // Prepared conversations: two-tone, its orange from the theme (wandIcon.tsx).
  wand: WandGlyph,
  // The composer's Attach.
  paperclip: () => <path d="m16 6-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551" />,
  // The editor's find bar: previous and next match, show the replace field.
  "arrow-up": () => (
    <>
      <path d="m5 12 7-7 7 7" /><path d="M12 19V5" />
    </>
  ),
  "arrow-down": () => (
    <>
      <path d="M12 5v14" /><path d="m19 12-7 7-7-7" />
    </>
  ),
  // A log's Follow the newest line (ui-log).
  "arrow-down-to-line": () => (
    <>
      <path d="M12 17V3" /><path d="m6 11 6 6 6-6" /><path d="M19 21H5" />
    </>
  ),
  "chevron-right": () => <path d="m9 18 6-6-6-6" />,
  // A list's pager (chevrons) and sort menu (SelectList).
  "chevron-left": () => <path d="m15 18-6-6 6-6" />,
  "chevron-down": () => <path d="m6 9 6 6 6-6" />,
  "arrow-up-down": () => (
    <>
      <path d="m21 16-4 4-4-4" /><path d="M17 20V4" /><path d="m3 8 4-4 4 4" /><path d="M7 4v16" />
    </>
  ),
  // For icon buttons, tabs and menus (wiki: Remote rendering, "What the Files UI needs").
  x: () => (
    <>
      <path d="M18 6 6 18" /><path d="m6 6 12 12" />
    </>
  ),
  plus: () => (
    <>
      <path d="M5 12h14" /><path d="M12 5v14" />
    </>
  ),
  lock: () => (
    <>
      <rect width="18" height="11" x="3" y="11" rx="2" ry="2" /><path d="M7 11V7a5 5 0 0 1 10 0v4" />
    </>
  ),
  // A list box option's toggle (Git's favourite branches); filled while pressed.
  star: () => <path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z" />,
  "shield-check": () => (
    <>
      <path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" /><path d="m9 12 2 2 4-4" />
    </>
  ),
  // The code editor's quick-fix mark in the gutter.
  lightbulb: () => <path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5M9 18h6M10 22h4" />,
  // The Updates strip's count (Marketplace).
  zap: () => <path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z" />,
  ellipsis: () => (
    <>
      <circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /><circle cx="5" cy="12" r="1" />
    </>
  ),
  "ellipsis-vertical": () => <><circle cx="12" cy="12" r="1" /><circle cx="12" cy="5" r="1" /><circle cx="12" cy="19" r="1" /></>,
  "loader-circle": () => <path d="M21 12a9 9 0 1 1-6.219-8.56" />,
  "shield-alert": () => <><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" /><path d="M12 8v4" /><path d="M12 16h.01" /></>,
  "trash-2": () => (
    <>
      <path d="M3 6h18" /><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" /><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" />
      <path d="M10 11v6" /><path d="M14 11v6" />
    </>
  ),
  copy: () => (
    <>
      <rect width="14" height="14" x="8" y="8" rx="2" ry="2" /><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
    </>
  ),
  pencil: () => (
    <>
      <path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />
      <path d="m15 5 4 4" />
    </>
  ),
  tag: () => (
    <>
      <path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z" />
      <circle cx="7.5" cy="7.5" r=".5" fill="currentColor" />
    </>
  ),
  file: () => (
    <>
      <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" />
    </>
  ),
  "file-code": () => (
    <>
      <path d="M10 12.5 8 15l2 2.5" /><path d="m14 12.5 2 2.5-2 2.5" /><path d="M14 2v4a2 2 0 0 0 2 2h4" />
      <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z" />
    </>
  ),
  // The Wiki's tab and pages.
  "book-open": () => (
    <>
      <path d="M12 7v14" />
      <path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z" />
    </>
  ),
  "file-text": () => (
    <>
      <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" />
      <path d="M10 9H8" /><path d="M16 13H8" /><path d="M16 17H8" />
    </>
  ),
  // Lucide's `file-braces`, of which `file-json` is the older name.
  "file-json": () => (
    <>
      <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" /><path d="M14 2v4a2 2 0 0 0 2 2h4" />
      <path d="M10 12a1 1 0 0 0-1 1v1a1 1 0 0 1-1 1 1 1 0 0 1 1 1v1a1 1 0 0 0 1 1" />
      <path d="M14 18a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1 1 1 0 0 1-1-1v-1a1 1 0 0 0-1-1" />
    </>
  ),
  image: () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" ry="2" /><circle cx="9" cy="9" r="2" />
      <path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" />
    </>
  ),
  save: () => (
    <>
      <path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" />
      <path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7" /><path d="M7 3v4a1 1 0 0 0 1 1h7" />
    </>
  ),
  // A link chip's default.
  link: () => (
    <>
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
    </>
  ),
  folder: () => (
    <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
  ),
  menu: () => (
    <>
      <path d="M4 12h16" /><path d="M4 6h16" /><path d="M4 18h16" />
    </>
  ),
  ...SHELL_ICONS, ...ZOOM_ICONS, ...STATUS_ICONS, ...FILE_ICONS, ...ROLE_ICON_DRAWINGS, ...PLUGIN_ICON_DRAWINGS, ...FORM_ICONS, ...LOG_ICONS, ...LINK_ICONS, ...SETTINGS_ICONS, ...MONITOR_ICONS, ...PLUGIN_VIEW_ICONS, // own files, for this file's length
  "arrow-right": () => (
    <>
      <path d="M5 12h14" /><path d="m12 5 7 7-7 7" />
    </>
  ),
  "arrow-right-left": () => (
    <>
      <path d="m16 3 4 4-4 4" /><path d="M20 7H4" /><path d="m8 21-4-4 4-4" /><path d="M4 17h16" />
    </>
  ),
  "grip-vertical": () => (
    <>
      <circle cx="9" cy="12" r="1" /><circle cx="9" cy="5" r="1" /><circle cx="9" cy="19" r="1" />
      <circle cx="15" cy="12" r="1" /><circle cx="15" cy="5" r="1" /><circle cx="15" cy="19" r="1" />
    </>
  ),
  "arrow-right-to-line": () => (
    <>
      <path d="M17 12H3" /><path d="m11 18 6-6-6-6" /><path d="M21 5v14" />
    </>
  ),
  "arrow-left": () => (
    <>
      <path d="m12 19-7-7 7-7" /><path d="M19 12H5" />
    </>
  ),
  // The avatar configurator's turn and flip of a piece.
  "rotate-ccw": () => (
    <>
      <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" /><path d="M3 3v5h5" />
    </>
  ),
  "rotate-cw": () => (
    <>
      <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" /><path d="M21 3v5h-5" />
    </>
  ),
  "flip-horizontal-2": () => (
    <>
      <path d="m3 7 5 5-5 5V7" /><path d="m21 7-5 5 5 5V7" /><path d="M12 20v2" /><path d="M12 14v2" /><path d="M12 8v2" /><path d="M12 2v2" />
    </>
  ),
  // A grant in the Activity log.
  "key-round": () => (
    <>
      <path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z" /><circle cx="16.5" cy="7.5" r=".5" fill="currentColor" />
    </>
  ),
  "undo-2": () => (
    <>
      <path d="M9 14 4 9l5-5" /><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11" />
    </>
  ),
  // The Screenshot plugin's header item, and the sketch's tools (ui-capture).
  camera: () => (
    <>
      <path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z" /><circle cx="12" cy="13" r="3" />
    </>
  ),
  circle: () => <circle cx="12" cy="12" r="10" />,
  // A plugin's `permissions.host` line on the add card.
  monitor: () => (
    <>
      <rect width="20" height="14" x="2" y="3" rx="2" /><path d="M8 21h8" /><path d="M12 17v4" />
    </>
  ),
  "move-up-right": () => (
    <>
      <path d="M13 5H19V11" /><path d="M19 5L5 19" />
    </>
  ),
  type: () => (
    <>
      <path d="M4 7V4h16v3" /><path d="M9 20h6" /><path d="M12 4v16" />
    </>
  ),
  // The Ctrl K palette and Settings › Keyboard shortcuts (piece 8).
  search: () => (
    <>
      <circle cx="11" cy="11" r="8" /><path d="m21 21-4.3-4.3" />
    </>
  ),
  settings: () => (
    <>
      <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  keyboard: () => (
    <>
      <rect width="20" height="16" x="2" y="4" rx="2" /><path d="M6 8h.01" /><path d="M10 8h.01" /><path d="M14 8h.01" />
      <path d="M18 8h.01" /><path d="M8 12h.01" /><path d="M12 12h.01" /><path d="M16 12h.01" /><path d="M7 16h10" />
    </>
  ),
  "flask-conical": () => (
    <>
      <path d="M14 2v6a2 2 0 0 0 .245.96l5.51 10.08A2 2 0 0 1 18 22H6a2 2 0 0 1-1.755-2.96l5.51-10.08A2 2 0 0 0 10 8V2" />
      <path d="M6.453 15h11.094" /><path d="M8.5 2h7" />
    </>
  ),
  "hard-drive": () => (
    <>
      <path d="M22 12H2" /><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" />
      <path d="M6 16h.01" /><path d="M10 16h.01" />
    </>
  ),
  house: () => (
    <>
      <path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" />
      <path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    </>
  ),
  package: () => (
    <>
      <path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z" />
      <path d="M12 22V12" /><path d="m3.3 7 7.97 4.57a2 2 0 0 0 1.46 0L20.7 7" /><path d="m7.5 4.27 9 5.15" />
    </>
  ),
  // The glyphs in a line of text (Glyph), as icons.css drew them: Settings, a store page, the cards.
  bot: () => (
    <>
      <path d="M12 8V4H8" /><rect width="16" height="12" x="4" y="8" rx="2" /><path d="M2 14h2" /><path d="M20 14h2" /><path d="M15 13v2" />
      <path d="M9 13v2" />
    </>
  ),
  // Settings › Providers & models.
  brain: () => (
    <>
      <path d="M12 5a3 3 0 1 0-5.997.125 4 4 0 0 0-2.526 5.77 4 4 0 0 0 .556 6.588A4 4 0 1 0 12 18Z" />
      <path d="M12 5a3 3 0 1 1 5.997.125 4 4 0 0 1 2.526 5.77 4 4 0 0 1-.556 6.588A4 4 0 1 1 12 18Z" />
      <path d="M15 13a4.5 4.5 0 0 1-3-4 4.5 4.5 0 0 1-3 4" /><path d="M17.599 6.5a3 3 0 0 0 .399-1.375" />
      <path d="M6.003 5.125A3 3 0 0 0 6.401 6.5" /><path d="M3.477 10.896a4 4 0 0 1 .585-.396" />
      <path d="M19.938 10.5a4 4 0 0 1 .585.396" /><path d="M6 18a4 4 0 0 1-1.967-.516" /><path d="M19.967 17.484A4 4 0 0 1 18 18" />
    </>
  ),
  "circle-help": () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3" /><path d="M12 17h.01" />
    </>
  ),
  "circle-play": () => (
    <>
      <circle cx="12" cy="12" r="10" /><polygon points="10 8 16 12 10 16 10 8" />
    </>
  ),
  coins: () => (
    <>
      <circle cx="8" cy="8" r="6" /><path d="M18.09 10.37A6 6 0 1 1 10.34 18" /><path d="M7 6h1v4" /><path d="m16.71 13.88.7.71-2.82 2.82" />
    </>
  ),
  eye: () => (
    <>
      <path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  // The "All tabs" list's toggle of a hidden tab.
  "eye-off": () => (
    <>
      <path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49" />
      <path d="M14.084 14.158a3 3 0 0 1-4.242-4.242" />
      <path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143" />
      <path d="m2 2 20 20" />
    </>
  ),
  // The notification card.
  bell: () => (
    <>
      <path d="M10.268 21a2 2 0 0 0 3.464 0" />
      <path d="M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326" />
    </>
  ),
  globe: () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" /><path d="M2 12h20" />
    </>
  ),
  kanban: () => (
    <>
      <path d="M6 5v11" /><path d="M12 5v6" /><path d="M18 5v14" />
    </>
  ),
  "layout-dashboard": () => (
    <>
      <rect width="7" height="9" x="3" y="3" rx="1" /><rect width="7" height="5" x="14" y="3" rx="1" />
      <rect width="7" height="9" x="14" y="12" rx="1" /><rect width="7" height="5" x="3" y="16" rx="1" />
    </>
  ),
  key: () => (
    <>
      <path d="m15.5 7.5 2.3 2.3a1 1 0 0 0 1.4 0l2.1-2.1a1 1 0 0 0 0-1.4L19 4" /><path d="m21 2-9.6 9.6" /><circle cx="7.5" cy="15.5" r="5.5" />
    </>
  ),
  "message-square": () => <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />,
  palette: () => (
    <>
      <circle cx="13.5" cy="6.5" r=".5" fill="currentColor" /><circle cx="17.5" cy="10.5" r=".5" fill="currentColor" />
      <circle cx="8.5" cy="7.5" r=".5" fill="currentColor" /><circle cx="6.5" cy="12.5" r=".5" fill="currentColor" />
      <path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z" />
    </>
  ),
  plug: () => (
    <>
      <path d="M12 22v-5" /><path d="M9 8V2" /><path d="M15 8V2" /><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" />
    </>
  ),
  // A branch: the mockup's .ico-branch (Lucide git-branch).
  "git-branch": () => (
    <>
      <path d="M6 3v12" /><circle cx="18" cy="6" r="3" /><circle cx="6" cy="18" r="3" /><path d="M18 9a9 9 0 0 1-9 9" />
    </>
  ),
  "share-2": () => (
    <>
      <circle cx="18" cy="5" r="3" /><circle cx="6" cy="12" r="3" /><circle cx="18" cy="19" r="3" /><path d="m8.59 13.51 6.83 3.98" />
      <path d="m15.41 6.51-6.82 3.98" />
    </>
  ),
  square: () => <rect width="18" height="18" x="3" y="3" rx="2" />,
  // A task list's done item (ui-markdown).
  "square-check": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" /><path d="m9 12 2 2 4-4" />
    </>
  ),
  "square-terminal": () => (
    <>
      <path d="m7 11 2-2-2-2" /><path d="M11 13h4" /><rect width="18" height="18" x="3" y="3" rx="2" ry="2" />
    </>
  ),
  // A hammer and a wrench, crossed: the default workspace avatar, an agent's tools.
  tools: () => (
    <>
      <path d="M10.4 4.8 4.8 10.4 7.6 13.2 13.2 7.6z" /><path d="M10.4 10.4 20 20" />
      <path d="M17.44 4.05A4.2 4.2 0 1 0 19.95 6.56L17.56 7.1 16.9 6.44z" /><path d="M13 11 4 20" />
    </>
  ),
  "triangle-alert": () => (
    <>
      <path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" /><path d="M12 9v4" /><path d="M12 17h.01" />
    </>
  ),
  wrench: () => (
    <path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z" />
  ),
  // Notifications (the bell's Do not disturb, a sound's ▶ and the volume, a plugin's notice).
  moon: () => <path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z" />,
  play: () => <path d="M8 5v14l11-7z" />,
  volume: () => <path d="M11 5 6 9H3v6h3l5 4z" />,
  "volume-2": () => (
    <>
      <path d="M11 5 6 9H3v6h3l5 4z" /><path d="M15.5 8.5a5 5 0 0 1 0 7" /><path d="M18.5 5.5a9 9 0 0 1 0 13" />
    </>
  ),
  puzzle: () => (
    <path d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z" />
  ),
};

/** The shell's own drawing of `name`; own keys only: `toString` must not reach Object's methods. */
const builtIn = (name: string) => (Object.hasOwn(ICONS, name) ? ICONS[name] : undefined);

/** What draws `name` at once: the shell's own drawings only, the placeholder for any other name. */
export function iconFor(name: string | null | undefined): () => JSX.Element {
  return (name ? builtIn(name) : undefined) ?? Placeholder;
}

/** Whether LucideIcon draws `name` (lucide/draw.tsx's drawable): undefined while the library loads. */
export const iconDrawable = (name: string): boolean | undefined => drawable(name, builtIn);

/** A Lucide icon: the shell's line-icon look (look.ts's SICO) unless `class` gives another. */
export function LucideIcon(props: { name: string | undefined | null; class?: string }) {
  const draw = () => drawingFor(props.name, builtIn);
  return (
    <Show when={props.name}>
      <svg class={props.class ?? SICO} viewBox="0 0 24 24" aria-hidden="true" data-icon={props.name ?? undefined}>
        <Dynamic component={draw()} />
      </svg>
    </Show>
  );
}

/** The library's own icon: look.ts's stroke, sized by the control it stands in. `class`: more classes. */
export function Icon(props: { name: string | undefined | null; class?: string }) {
  return <LucideIcon name={props.name} class={cx(ICON, props.class)} />;
}

/**
 * An icon in a line of text: the text's size (1em) on its baseline, in currentColor, as
 * icons.css's `.ico` masks were. `class` places it, or sizes it where it stands (`inline-[1.15rem]`).
 */
export function Glyph(props: { name: string; class?: string }) {
  return <LucideIcon name={props.name} class={cx(GLYPH, props.class)} />;
}
