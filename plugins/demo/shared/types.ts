// What the backend's handlers answer and its events carry, used by both sides: the views import
// these types and the event name only, so nothing of the backend is bundled into them.

/** One roll, as `roll` answers it and as the "dice" card's `data`. */
export type Roll = {
  count: number;
  sides: number;
  rolls: number[];
  total: number;
  /**
   * The picture of each die, one per roll (`null`: none for that die), lent by the dice-faces plugin
   * through the slot `demo.face`. Absent when it gave none: then `facesWhy` may say why.
   */
  faces?: (string | null)[];
  facesWhy?: string;
};

/** `history`'s answer: the rolls so far and the last ones, newest first. */
export type History = { count: number; recent: Roll[] };

/**
 * The event the backend sends after each roll, the Assistant's or a view's (`pushEvent`); its
 * views hear it with `onViewEvent`. Its data is a {@link History}: the history after the roll, enough to redraw without a call.
 */
export const ROLLED = "rolled";

/** The sandbox probes `probe` runs (`{ what }`), each a file use the Activity pane shows. */
export type ProbeName = "read-workspace" | "write-workspace" | "leave-sandbox";

/** `probe`'s answer: what was tried, on which path inside the component, and whether it was allowed. */
export type Probe = { what: ProbeName; path: string; allowed: boolean; message: string };

/**
 * The notice the backend sends the Log tab's lines as (`log.feed`): the tab's `ui-log` names it in
 * its `feed`, so the shell hands its data (`append`'s arguments plus `log`) straight to the widget.
 */
export const FEED = "log.feed";

/**
 * Whether the backend's ticker runs, and the number of its last line: what `log.ticker.start`,
 * `log.ticker.stop` and `log.ticker.state` answer, and the data of the event {@link TICKER}.
 */
export type TickerState = { on: boolean; line: number };

/** The event the views hear when the ticker starts or stops; its data is a {@link TickerState}. */
export const TICKER = "log.ticker";

/** `log.flood { log, count }`'s answer: how many lines were sent, in how many notices. */
export type Flood = { lines: number; notices: number };
