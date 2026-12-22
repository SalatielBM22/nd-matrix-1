### D112. The real packed sample stream decodes in the SY unpacker and carries no pitch entry; the handler sweep finds no writer; `--sample-pitch fw` stays opt-in

- **Status:** accepted 2026-11-15
- **Decided by:** Yuri Olive (follow-up task from the parent session; evidence [sy-pitch-entry-writer](../research/sy-pitch-entry-writer.md) section 8)
- **Context:** D111 left the real SDRAM stream through the external-port DMA as the best open lead for the writer of `e`.
- **Decision:** (1) `sharc-ref stream VOICE path=FILE` models the DMA with the real `.nsmp4` stroke payload (big endian words byte swapped); the first 32 frames of the ring equal `sample_dump` times `2^-6` after the tail filter (max error 1.686e-11, VERIFIED). (2) The stream has no pitch word; 400 ISRs write nothing into `0x93500..0x935A0`. (3) 224 header fills over all unpacker handlers (`refill VOICE fill=WORD`), vectors 1 and 12 and opcode 9 write nothing into it. (4) `--sample-pitch fw` stays opt-in; no engine change, no golden or `render_hash` moves. (5) Open: blocks with `ns` not a multiple of 32 desynchronise the model after the first block.
- **Why:** D22 needs a written value verified end to end; none exists to port. The stream result closes the page-borne lead.
- **Alternatives:** Keep the synthetic header only (rejected: it cannot show whether the page carries `e`).
- **Impact:** `sharc-ref` commands `stream` and `refill fill=`, scenario `sy_isr_stream.scn`, research section 8, OQ22, ROADMAP, audio-remaining row 2; no render change.
