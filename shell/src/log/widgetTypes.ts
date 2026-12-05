// What a log widget is given and what it gives back (split from LogWidget.tsx).

import type { LogLevel, LogMatchOptions, LogTimestamps, LogToolbarControl } from "@papote/plugin";
import type { Density } from "./LogRows";
import type { LogEntry } from "./store";

export interface LogWidgetProps {
  entry: LogEntry;
  label: string;
  placeholder: string;
  density: Density;
  lineNumbers: boolean;
  timestamps: LogTimestamps;
  wrap: boolean;
  ansi: boolean;
  controls: readonly LogToolbarControl[];
  /** The view's `follow`: read at first, and again each time it changes. */
  follow: boolean;
  cwd: string;
  announce: "off" | "summary";
  locale: string;
  /** Sends an event to the view (only those it listens to go). */
  emit: (name: string, payload: unknown) => void;
  /** What commands need of the drawing; given once it is drawn. */
  onApi?: (api: LogApi) => void;
  /** Ids for tests and links. */
  id?: string;
}

export interface LogApi {
  reveal: (line: number, align: "start" | "center" | "nearest") => void;
  follow: (on: boolean) => void;
  openFind: (query?: string, options?: Partial<LogMatchOptions>) => void;
  closeFind: () => void;
  setFilter: (next: { text?: string; options?: Partial<LogMatchOptions>; levels?: readonly LogLevel[] }) => void;
  select: (from: number, to: number) => void;
}
