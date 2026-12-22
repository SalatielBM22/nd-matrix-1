### D1139. Rotor stop positions use the firmware angles

- **Status:** accepted
- **Decided by:** agent, under the owner's ask to settle ASSUMED organ values the firmware can answer
- **Context:** `STOP_ANGLE_RAD` was guessed from the position names (±60 and ±120 degrees).
- **Decision:** use the ARM values: 0, ±45, ±135 and 180 degrees from Front Center.
- **Why:** they are read from the image (`tools/arm_rotor_stop.py`, [organ-rotor-stop](../research/organ-rotor-stop.md)); a guess has no claim against them. The position is already a user choice with default `Free`, so no extra opt-in flag.
- **Alternatives:** keep the guess behind a flag; wait for a hardware recording.
- **Impact:** renders that choose a position change; default renders do not.
