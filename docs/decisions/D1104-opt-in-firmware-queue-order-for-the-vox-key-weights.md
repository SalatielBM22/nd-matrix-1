### D1104. Opt-in firmware queue order for the Vox key weights

- **Status:** accepted
- **Decided by:** research task.
- **Context:** `vox_timeline.rs` gave every footage slot a fixed delay, verified for four slots on a capture whose tick counts it read without the slot identity. The firmware orders the messages by queue position and rotates the list by the note ([organ-vox-queue](../research/organ-vox-queue.md)).
- **Decision:** `--vox-key-queue on` (`organ/vox_queue.rs`) applies the firmware order and ticks. The default keeps the fixed delays.
- **Why:** It changes the attack on three of four keys with the default drawbars, so it is opt-in.
- **Alternatives:** Flip the default now (rejected: opt-in rule of the task). Model the free-running drain phase (rejected: no capture of it against real key events).
- **Impact:** Default render unchanged. The switch survives Layer Init.
