// The terminal widget's contract (wiki: Terminal widget): the props of `ui-terminal`, the events it
// sends a view and the commands a view sends it. The shell draws it on xterm.js for a session the
// core owns; the bytes travel between the core and the shell (`pty.*`) and never pass through the
// view, so no event carries what was typed or printed and no command writes to the session.
// Built: step 12 of the Terminal plugin's build order (the node over a fake wire: size to cells,
// keys out as input, the theme, `focus`, `clear`, `scroll`, `select.*`, `zoom`, `refit`). The real
// wire is step 13; find (`find.*`, the `find` event) and links (`links`, `cwd`, the `link`
// event) are built with step 14, whose menu and copy are still to come; bell, title and the
// reserved keys step 15.

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a
   command or event without arguments takes none, which is what `{}` means here. */

/** The controls a terminal may draw over its screen; none by default. */
export type TerminalToolbarControl = "find" | "copy" | "paste" | "clear" | "bottom";

/** The props of `ui-terminal`. */
export interface TerminalProps {
  /** The session id (`t_7`), one of the plugin's own. An unknown or ended one shows the placeholder or its last screen. */
  session: string;
  /** The accessible name ("Terminal: dev server"), the view's own words. */
  label: string;
  /** Never sends input nor sets the size: a viewer. Default false. */
  readOnly?: boolean;
  /** {@link TERMINAL_FONT_SIZE}: 8 to 32, clamped. A zoom by the person sends `options`; setting the prop again puts it back. */
  fontSize?: number;
  /** Default: the shell's code font stack. */
  fontFamily?: string;
  /** Default `block`. */
  cursorStyle?: "block" | "bar" | "underline";
  /** Default true; off under `prefers-reduced-motion` whatever this says. */
  cursorBlink?: boolean;
  /** Lines held: {@link TERMINAL_SCROLLBACK}, clamped, never refused. */
  scrollback?: number;
  /** Default `visual`. */
  bell?: "off" | "visual" | "sound";
  /** Copy a selection as soon as it is made. Default false. */
  copyOnSelect?: boolean;
  /** Ask before a paste holding a newline, when the program did not ask for bracketed paste. Default true. */
  warnMultilinePaste?: boolean;
  /** Detect URLs and paths in the output. Default true. */
  links?: boolean;
  /** The workspace-relative folder relative paths in the output resolve against (a `link` event's `resolved`). */
  cwd?: string;
  /** The controls drawn over the screen. Default `[]`: the right-click menu and keys do the work. */
  toolbar?: TerminalToolbarControl[];
  /** Shown while there is no session. */
  placeholder?: string;
  /**
   * Take the focus when drawn. Default false. Like the `focus` command, a request honoured only
   * when the focus is in the view, on nothing, or within about a second of the person's key or
   * click in the view; otherwise ignored.
   */
  autoFocus?: boolean;
}

/**
 * Where a terminal stands: attaching to its session, painting the core's snapshot, live, the
 * session ended, detached (hidden, or the socket dropped), or refused by the core (`message`).
 */
export type TerminalPhase = "attaching" | "replaying" | "live" | "ended" | "detached" | "refused";

/** How find matches, as the log's find. */
export interface TerminalMatchOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  /**
   * A regular expression. Only the person turns it on, in the find bar: a view's `find.open`
   * ignores it and sends a query as literal text (`regexp: false`), since the search runs on the
   * window's thread, where a pattern that backtracks would hang it.
   */
  regexp: boolean;
}

/**
 * A link the person activated (Ctrl or Cmd click). A URL is opened by the shell as well, in the
 * Browser tab when the workspace has the Browser plugin (Shift held too: the system's browser), else
 * in the system's browser; a path is only reported, and the view opens it. `at` is the buffer's line, from 1.
 */
export type TerminalLinkEvent =
  | { kind: "url"; href: string; at: number }
  | {
      kind: "path";
      /** As written in the output. */
      path: string;
      /** `path` against `cwd`; absent for an absolute path or one that climbs above the root. */
      resolved?: string;
      line?: number;
      col?: number;
      at: number;
    };

/** The events of `ui-terminal`, sent only for the names in the node's events list; none carries output or typed text. */
export interface TerminalEvents {
  /** Attached, after the snapshot: `holder` whether this widget holds the session; resume from `seq`. */
  ready: { stream: string; holder: boolean; cols: number; rows: number; seq: number };
  /** The phase changed; `message` the core's words for `refused`. */
  state: { phase: TerminalPhase; message?: string };
  /** The program set a title (OSC 0 or 2): untrusted text, at most 256 characters, throttled 250 ms. */
  title: { title: string };
  /** BEL, at most one a second. */
  bell: Record<never, never>;
  /** The session ended. */
  exit: { code: number | null };
  /** The holder's size changed. */
  resize: { cols: number; rows: number };
  /** This widget gained or lost the hold. */
  holder: { holding: boolean };
  /** The terminal gained or lost the focus. */
  focus: { on: boolean };
  link: TerminalLinkEvent;
  /** The selection changed; the count of characters only. Throttled 100 ms. */
  selection: { chars: number };
  /** The find bar changed; throttled 250 ms. */
  find: { query: string; options: TerminalMatchOptions; open: boolean; count?: number };
  /** The person zoomed. */
  options: { fontSize: number };
  /** `bad-args`, `refused`, `too-large` (a paste). */
  error: { code: "bad-args" | "refused" | "too-large"; message: string };
}

/**
 * The commands a view sends `ui-terminal` (`view.command`); one sent before the widget is drawn
 * waits (32 per node). There is deliberately no `paste`, `send`, `write` nor `copy`: a view
 * cannot type as the person, nor write the clipboard without the person's gesture.
 */
export interface TerminalCommands {
  /**
   * Focuses the terminal: honoured only when the focus is already in the view, on nothing, or
   * within about a second of the person's key or click in the view; otherwise ignored, so a view
   * never sends the person's typing to a session.
   */
  focus: Record<never, never>;
  /** Clears the widget's screen and scrollback; the core's ring and the program are untouched. */
  clear: Record<never, never>;
  scroll: { to: "top" | "bottom" };
  /** Opens find, with `query` as literal text: a view's `regexp` is ignored (see {@link TerminalMatchOptions}). */
  "find.open": { query?: string; options?: Partial<TerminalMatchOptions> };
  "find.close": Record<never, never>;
  "find.next": Record<never, never>;
  "find.prev": Record<never, never>;
  "select.all": Record<never, never>;
  "select.clear": Record<never, never>;
  /** Changes the font size by `delta` points, or back to the prop's with `reset`. */
  zoom: { delta: number } | { reset: true };
  /** Measures the box again (a view that resized a pane itself). */
  refit: Record<never, never>;
}

export type TerminalCommand = keyof TerminalCommands;

/** The command names `ui-terminal` takes; any other is refused with `bad-command`. */
export const TERMINAL_COMMANDS = [
  "focus",
  "clear",
  "scroll",
  "find.open",
  "find.close",
  "find.next",
  "find.prev",
  "select.all",
  "select.clear",
  "zoom",
  "refit",
] as const satisfies readonly TerminalCommand[];

/** The font size's range and the default used until the plugin's setting gives one. */
export const TERMINAL_FONT_SIZE = { default: 13, min: 8, max: 32 } as const;
/** Lines held. */
export const TERMINAL_SCROLLBACK = { default: 10_000, min: 100, max: 100_000 } as const;
/** The smallest size the widget fits to, in cells. */
export const TERMINAL_MIN_SIZE = { cols: 20, rows: 5 } as const;
/** The largest piece of input sent at once, in bytes; a paste is cut into pieces of this size. */
export const TERMINAL_INPUT_MAX_BYTES = 64 * 1024;
