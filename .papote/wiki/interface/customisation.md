# Customisation

Using a workspace changes nothing; only asking for a change does. There is no build phase: the first plugin makes a workspace usable, and every later step is small, optional and asked for in a conversation.

The core has no customisation record of its own. A change is made by asking an agent to write or change a plugin ([[Plugin writer agent]], [[Plugin SDK]]), added to the workspace like any other ([[Plugin runtime]]). It stays inside the slots and the sandbox ([[Plugin sandbox]]), and it is not confirmed beforehand ([[Agent–user interaction#Approval]]): to revert, ask the Assistant or edit the files.

The target design (customisations as plugin-shaped folders in the workspace, each step previewed, kept or discarded, with its own history, Undo and Share) is on the [[Roadmap#5. Customisation]]. Mockups: [papote/diet-plan#customise-step](../../../.papote/design/papote/diet-plan/customise-step.html), [papote/diet-plan#customise-preview](../../../.papote/design/papote/diet-plan/customise-preview.html), [papote/diet-plan#customise-history](../../../.papote/design/papote/diet-plan/customise-history.html), [papote/generic#glue-inside](../../../.papote/design/papote/generic/glue-inside.html).
