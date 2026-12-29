// The "Reviewed by Papote" mark: the Papote team read this plugin's code before adding it to the
// catalogue. Drawn beside the publisher on a Marketplace card, the store page, the install view and
// its confirmation, and only when the listing says so (`reviewed`); it is separate from the
// source's origin badge. The badge's text is its accessible name; the title says what it means.

import { Badge } from "../lib";
import { mx } from "../../state/marketStrings";

export function ReviewedMark() {
  return (
    <span data-part="reviewed">
      <Badge tone="success" icon="shield-check" title={mx("card.reviewedTitle")}>{mx("card.reviewed")}</Badge>
    </span>
  );
}
