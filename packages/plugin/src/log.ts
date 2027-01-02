// The log widget's contract (wiki: Log widget): the props of `ui-log`, the events it sends a view,
// the commands a view sends it, and the shape of what `feed` routes to it. The widget is drawn by
// the shell; its lines live in the shell's log store, keyed by the view's `log` id, so a view
// sends only new text and never holds or re-sends the log.
// Built: stage L1 (append and feed, the cap, ANSI, following) and L2 (find, filter, links, wrap,
// the context menu, `announce`); stored logs read in pages (`source`) are L3.

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a
   command or event without arguments takes none, which is what `{}` means here. */

/** A line's level: the view's (or `detectLevel`'s guess); drawn with a gutter mark and a hidden prefix. */
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

/** Where a line came from: `system` is the widget's own notes and a prompt (`$ pnpm dev`), drawn muted. */
export type LogStream = "stdout" | "stderr" | "system";

/** One line a view built: `ts` in epoch milliseconds, when the program wrote it. */
export interface LogLine {
  text: string;
  level?: LogLevel;
  ts?: number;
  stream?: LogStream;
}

/**
 * Output as read from a pipe: split at `\n` and `\r\n`, the last unfinished line kept open per
 * stream and completed by the next chunk of that stream. The whole chunk shares `ts` and `level`.
 */
export interface LogChunk {
  text: string;
  stream?: LogStream;
  ts?: number;
  level?: LogLevel;
}

/**
 * `append`'s arguments, one of three: a raw chunk, lines already split, or `close` (finishes the
 * open line of `stream`, or of every stream; the program ended without a final newline). One
 * `append` is at most {@link LOG_APPEND_MAX_BYTES} of JSON text, else it is refused with
 * `error { code: "too-large" }` and nothing is added.
 */
export type LogAppendArgs = LogChunk | { lines: LogLine[] } | { close: true; stream?: LogStream };

/**
 * What a view event named by a node's `feed` carries (`plugin.event`'s `data`): `append`'s
 * arguments and the `log` they go to. At most 64 KiB, the view-event cap.
 */
export type LogFeedData = LogAppendArgs & { log: string };

/** The toolbar controls the widget can draw, in this order; a narrow widget moves levels, time, wrap and copy into its ⋯ menu. */
export type LogToolbarControl = "find" | "filter" | "levels" | "wrap" | "time" | "follow" | "copy";

/** The props of `ui-log`. */
export interface LogProps {
  /** The log's id, the view's choice (Runner: the run's id). Two nodes with one id show one buffer. */
  log: string;
  /** The accessible name ("Log of dev"), the view's own words. */
  label: string;
  /**
   * The name of a view event (`plugin.event`) whose `data` ({@link LogFeedData}) the shell
   * hands straight to the log `data.log`, without the worker: the store keeps taking it while the
   * node is hidden. View events for a log no node has drawn yet wait for it (32 at most per log).
   */
  feed?: string;
  /**
   * A column before each line: `time` (`HH:mm:ss`) or `elapsed` since the first held line. Default
   * `off`. The person cycles it with the toolbar's Time (sends `options`); setting the prop again puts it back.
   */
  timestamps?: LogTimestamps;
  /** Wrap long lines at the widget's width. Default false. The person toggles it (sends `options`); setting the prop again puts it back. */
  wrap?: boolean;
  /**
   * The folder (workspace-relative, as `ui-markdown`'s `path`) relative paths in lines are resolved
   * against: a `link` event's `resolved`. Absent: `resolved` is the path itself, when relative.
   */
  cwd?: string;
  /**
   * `summary`: while lines arrive and the log has the focus, a screen reader hears "128 new lines, 2
   * errors" at most once each 10 s. Default `off`: the view announces what matters itself.
   */
  announce?: "off" | "summary";
  /** The line number column. Default true. */
  lineNumbers?: boolean;
  /**
   * Stay on the newest line. Default true. The person's scrolling changes it at once and sends
   * `follow`; setting the prop again (or the command) puts it back.
   */
  follow?: boolean;
  /** Read ANSI escapes (colours, styles, `ESC [ K`). Default true; false strips them. */
  ansi?: boolean;
  /** Guess `level` from a line that has none (a leading `ERROR`, `WARN`, `error:`…). Default false. */
  detectLevel?: boolean;
  /**
   * Lines held, 100 up to the person's Settings maximum, clamped (never refused). Default: the
   * Settings value (10,000 unless changed). The memory cap is the person's alone.
   */
  maxLines?: number;
  /** Row height: 22 px `compact` (default) or 28 px `regular`. */
  density?: "compact" | "regular";
  /** Which controls the widget draws; default all; `[]` draws none and the view uses commands. */
  toolbar?: LogToolbarControl[];
  /** Shown while the log is empty ("Waiting for output…"), the view's words. */
  placeholder?: string;
}

export type LogTimestamps = "off" | "time" | "elapsed";

/** How find and the filter's text match: the editor's find options. */
export interface LogMatchOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  /**
   * A regular expression. Only the person turns it on, in the toolbar: a view's `find.open` and
   * `filter.set` ignore it and set their text as literal text (`regexp: false`), since the search
   * runs on the window's thread, where a pattern that backtracks would hang it.
   */
  regexp: boolean;
}

/**
 * A link the person activated. A URL (`https:`, or `http:` on `localhost`, `127.0.0.1` or `[::1]`;
 * a program's OSC 8 link under the same rule) is opened by the shell as well, in the Browser tab when
 * the workspace has the Browser plugin, else in the system's browser; a path
 * is only reported: the view opens it (Files: `navigate` with `line`). `text` is the link's words,
 * `at` the line's number.
 */
export type LogLinkEvent =
  | { kind: "url"; href: string; text: string; at: number }
  | {
      kind: "path";
      /** As written in the line. */
      path: string;
      /** `path` against `cwd`, `/`-separated, percent-decoded, no `?query`; absent for an absolute path or one that climbs above the root. */
      resolved?: string;
      line?: number;
      col?: number;
      text: string;
      at: number;
    };

/** The events of `ui-log`; none carries line text. Line numbers count from 1 since the last `clear`. */
export interface LogEvents {
  /**
   * The node is drawn and its store known (also after the view restarted): `first` and `total`
   * the numbers of the oldest and the newest line held, `held` how many. Resume from `total`.
   */
  ready: { first: number; total: number; held: number };
  /** Following switched, by the person or by the view. */
  follow: { on: boolean };
  /** The lines on screen; throttled 100 ms. */
  scroll: { first: number; last: number };
  /** The cap dropped `count` lines since the last one; `first` is the oldest held now. At most one a second. */
  dropped: { count: number; first: number };
  /** After `clear`. */
  cleared: Record<never, never>;
  /** `too-large`, `bad-args`. */
  error: { code: string; message: string };
  /** A link was activated (a click, Enter on the current line, the context menu's Open link). */
  link: LogLinkEvent;
  /** The find bar changed; throttled 250 ms. `count` is absent while the expression does not compile; at most 10,000. */
  find: { query: string; options: LogMatchOptions; open: boolean; count?: number };
  /** The filter changed: `shown` lines of the `held`. An empty `levels` shows every level. */
  filter: { text: string; options: LogMatchOptions; levels: LogLevel[]; shown: number; held: number };
  /** The person toggled wrap or cycled the time column. */
  options: { wrap: boolean; timestamps: LogTimestamps; lineNumbers: boolean };
  /** The selection changed (line numbers, never the text); throttled 100 ms. `lines: 0` when none. */
  selection: { from: number; to: number; lines: number };
}

/** The commands a view sends `ui-log` (`view.command`); one sent before the widget is drawn waits. */
export interface LogCommands {
  /** New output; see {@link LogAppendArgs}. */
  append: LogAppendArgs;
  /** Empties the buffer and restarts the numbering at 1; sends `cleared`. */
  clear: Record<never, never>;
  /** A full-width rule with words ("Restarted 10:42"), counted as a line of stream `system`. */
  divider: { label: string; tone?: "neutral" | "success" | "danger" };
  /** Scrolls to line `line` (stops following unless it is the newest). */
  reveal: { line: number; align?: "start" | "center" | "nearest" };
  /** Turns following on (scrolls to the end) or off. */
  follow: { on: boolean };
  /** Opens the find bar, with `query` and `options` when given; sends `find`. */
  "find.open": { query?: string; options?: Partial<LogMatchOptions> };
  "find.close": Record<never, never>;
  /** Sets the filter: what is given replaces, what is left out stays. `levels: []` shows every level. Sends `filter`. */
  "filter.set": { text?: string; options?: Partial<LogMatchOptions>; levels?: LogLevel[] };
  /** Selects lines `from` to `to` (those the filter shows), as Ctrl A does for all, and reveals `from`. */
  select: { from: number; to: number };
}

export type LogCommand = keyof LogCommands;

/** The command names `ui-log` takes; any other is refused with `bad-command`. */
export const LOG_COMMANDS = ["append", "clear", "divider", "reveal", "follow", "find.open", "find.close", "filter.set", "select"] as const satisfies readonly LogCommand[];

/** The largest `append`, in bytes of its JSON text: a margin under a worker message's 1,000,000. */
export const LOG_APPEND_MAX_BYTES = 256 * 1024;
/** A held line over this many characters is cut, and ends with a note of how many more there were. */
export const LOG_LINE_MAX_CHARS = 20_000;
/** The Settings default and range of the lines held per log. */
export const LOG_LINES = { default: 10_000, min: 100, max: 100_000 } as const;
/** The Settings default and range of the text held per log, in MiB. */
export const LOG_MIB = { default: 8, min: 1, max: 64 } as const;
