// "Start from an example" (wiki: Prepared conversations › Screens › 4, the empty state): the editor
// opens on this filled-in preset, not saved until the person presses Save. It has inputs, so it
// shows how the Start dialog asks for them, and offers itself in the New menu.

import { inputFormOf } from "./preparedInputs";
import { NEW_MENU_PLACE } from "./preparedSettingsPlaces";
import type { PresetForm } from "./preparedForm";
import { pst } from "./preparedSettingsStrings";

export function exampleForm(): PresetForm {
  return {
    title: pst("example.title"),
    icon: "search",
    places: [NEW_MENU_PLACE],
    prompt: [
      "Review ticket {{ input.ticket }} in {{ papote.workspace }}.",
      "{% if input.urgent %}It is urgent: list the blockers first.{% endif %}",
      "Today is {{ papote.date }}.",
    ].join("\n"),
    agent: "",
    provider: "",
    model: "",
    effort: "",
    inputs: [
      inputFormOf({ name: "ticket", label: pst("example.ticket"), type: "text", required: true }),
      inputFormOf({ name: "urgent", label: pst("example.urgent"), type: "bool" }),
    ],
  };
}
