### D487. Modern UI: layer select and layer on/off are separate buttons

- **Status:** proposed (renumber on merge).
- **Decided by:** user request (issue #969 follow-up, bean `ns4-p969`).
- **Context:** One A / B / C button both picked the layer the strip edits and switched it on or off, so turning a layer on or off took one or two clicks depending on which layer had the focus. A user reported it as tedious.
- **Decision:** In the Modern UI strips of Organ, Piano and Synth the letter only selects the layer and a power button under it only toggles the layer. Selecting an off layer keeps it off; toggling does not move the focus.
- **Why:** A mouse has no long press convention, and each action should take one click whatever has the focus.
- **Alternatives:** Keep the hardware-like single button (rejected: the reported problem); double click to toggle (rejected: not discoverable).
- **Impact:** `modern_ui/bays/`, `modern_ui/zones.rs`, [control-inventory](../specs/control-inventory.md) 9b.2. Faders are 22 px shorter. The classic panel is unchanged.
