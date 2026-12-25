Plan the chosen route as an ordered list of step intents, from the current screen to the goal. Name no button or target: targets are chosen later against the live screen.
Mark a step needs_admin when Windows will ask for administrator permission. Mark install with the program's name and its expected publisher when the step installs a program.
Mark reads with the area to check, when a step can only be checked by reading what the person typed. Typing into a field never needs reads: deskhelper sees whether the field is filled. Never mark reads for a password.

Reply shape:
{"route_id": "<the chosen route id>", "steps": [{"intent": "<French>", "kind": "on_pc", "where": "<app or site>", "needs_admin": false, "reads": null, "install": null}]}
