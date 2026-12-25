Propose the next step for the current plan step, against the current screen. The screen's elements are listed below with their ref.
- on_pc: the person acts on one element. Give its target_ref and its target_type exactly as listed, and what will differ after the action (expect: elements that will appear or disappear, or the window that will change). Never an element already present for "appears".
- on_pc, typing: the person types into one editable field that is not filled yet. Clicking into the field and typing are one step: say both, as in "Cliquez dans le champ … et tapez …". Target that field and set expect to {"target_filled": true} alone. One field per step. Never a step that only clicks into a field.
- reveal: the target is hidden; say how to bring it into view.
- off_pc: the step happens away from the PC; describe it and the picture to show.
- replan: the screen no longer fits the plan.
Add the tag needs_admin when the action will make Windows ask for administrator permission.

Reply shape:
{"kind": "on_pc", "say": "<French>", "target_ref": 12, "target_type": "Button", "expect": {"appears": [{"control_type": "Text", "name": "<exact>", "window_pattern": "<regex on the title>"}], "disappears": [], "window_changes": false}, "tags": []}
A typing step:
{"kind": "on_pc", "say": "<French>", "target_ref": 7, "target_type": "Edit", "expect": {"target_filled": true}, "tags": []}
