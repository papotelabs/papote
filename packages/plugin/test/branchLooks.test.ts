// The looks Git's branch switcher needed of the contract (wiki: Remote rendering, "Built: what
// Git's branch switcher lacked"): `ui-panel`'s `tone`, `ui-listbox`'s `mono`, `check` and `groups`
// with an option's `trailing` and `group`, and `ui-text-field`'s `search` and `keyHint`.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ChoiceOption, type ChoiceToggle, type ComponentEvents, type ComponentProps, type ListboxGroup } from "../src/components";
import type { Tone } from "../src/contract";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("ui-panel's tone", () => {
  it("is a prop of the panel, typed as the tones", () => {
    expect(COMPONENTS["ui-panel"].props).toContain("tone");
    expectTypeOf<ComponentProps["ui-panel"]["tone"]>().toEqualTypeOf<Tone | undefined>();
  });
});

describe("ui-listbox's rows and groups", () => {
  it("lists mono, check and groups among its props", () => {
    expect(COMPONENTS["ui-listbox"].props).toEqual(["value", "options", "label", "disabled", "mono", "check", "groups"]);
    expectTypeOf<ComponentProps["ui-listbox"]["mono"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-listbox"]["check"]>().toEqualTypeOf<"start" | "end" | undefined>();
    expectTypeOf<ComponentProps["ui-listbox"]["groups"]>().toEqualTypeOf<ListboxGroup[] | undefined>();
    expectTypeOf<ChoiceOption["trailing"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<ChoiceOption["group"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<ChoiceOption["toggle"]>().toEqualTypeOf<ChoiceToggle | undefined>();
  });

  it("sends toggle for an option's toggle button", () => {
    expect(COMPONENTS["ui-listbox"].events).toEqual(["change", "toggle"]);
    expectTypeOf<ComponentEvents["ui-listbox"]["toggle"]>().toEqualTypeOf<{ value: string; pressed: boolean }>();
  });

  it("builds the branch list a view sends", () => {
    const v = createView(port);
    const list = v.el("ui-listbox", {
      label: "Branches",
      value: "main",
      mono: true,
      check: "start",
      groups: [{ key: "local", label: "Local branches", trailing: "2" }],
      options: [
        { value: "main", label: "main", detail: "origin/main", trailing: "↑3 ↓1", group: "local" },
        { value: "fix", label: "fix/runner", icon: "lock", disabled: true, group: "local" },
      ],
    });
    expect(list.props).toMatchObject({ mono: true, check: "start" });
  });
});

describe("ui-text-field's search look", () => {
  it("lists search and keyHint among its props", () => {
    expect(COMPONENTS["ui-text-field"].props).toEqual(expect.arrayContaining(["search", "keyHint"]));
    expectTypeOf<ComponentProps["ui-text-field"]["search"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-text-field"]["keyHint"]>().toEqualTypeOf<string | undefined>();
  });
});
