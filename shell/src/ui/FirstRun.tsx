// Home before any workspace exists (logo mockup, in-app.html screen 4, "First run"): Start here, what
// a workspace is, and the arrow figure, turned to point at the one button that makes the first. The
// arrow is the only figure that gives an order, so it is kept for this place.

import { EmptyFigure } from "./brand/EmptyFigure";
import { EMPTY_LINE, EMPTY_POINT, EMPTY_STACKED, EMPTY_TITLE } from "./brand/emptyLook";
import { cx } from "./lib/native";
import { Button } from "./lib";
import { et } from "../state/emptyStrings";

export function FirstRun(props: { onCreate: () => void }) {
  return (
    <div class={cx(EMPTY_STACKED, "pbe-6")} data-empty="first-run">
      <h3 class={EMPTY_TITLE}>{et("home.firstTitle")}</h3>
      <p class={EMPTY_LINE}>{et("home.firstLine")}</p>
      <div class={EMPTY_POINT}>
        <EmptyFigure name="arrow" area="page" size="action" ground="bg" turn={90} />
        <Button tone="primary" size="large" data-action="first-workspace" aria-haspopup="dialog" onPress={() => { props.onCreate(); }}>
          {et("home.firstAction")}
        </Button>
      </div>
    </div>
  );
}
