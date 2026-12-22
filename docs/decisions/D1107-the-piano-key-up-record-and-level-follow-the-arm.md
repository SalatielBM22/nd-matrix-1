### D1107. The piano key-up record and level follow the ARM, under the existing opt-ins

- **Status:** accepted.
- **Context:** the key-up level between velocities 100 and 127 was an ASSUMED ramp to 0.922, taken from one sound. ARM runs show a per-sound step function ([piano-release-level](../research/piano-release-level.md)).
- **Decision:** `NpnoLevel::key_up` implements the ARM record choice and level. `--piano-keyup-fw` and `--piano-slew-fw` use it for sounds with a level model, both for the sample and for the level, with no 8x cap.
- **Why:** VERIFIED on 70 words of five sounds; the engine key-up path picked its stroke by another rule, so level and sample could disagree.
- **Alternatives:** keep the ramp (rejected: wrong on several sounds); a third flag (rejected: both flags already mean "the firmware key-up record").
- **Impact:** the default render is unchanged; renders with either flag change on `.npno` sounds.
- **Decided by:** agent, within the task's opt-in rule.
`python tools/check_decisions.py` checks the files. On a pull request, CI also fails a new file that is not named after that PR.
