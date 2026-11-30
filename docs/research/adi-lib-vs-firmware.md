# ADI runtime and DSP library assembly against the five DSP images

Checked: 2026-11-29.
Sources: CCES 2.12.1 `SHARC/lib/src/{libdsp_src,libc_src,libcc_src}/*.asm` (assembled locally with `easm21k -proc ADSP-21489 -si-revision any`, never copied into the repository, D20), the five DSP images of OS v1.66 (`tools/ns4_dsp_images.py`, local only).
Question: does the firmware contain code assembled from ADI's own library routines (FFT, biquad, FIR, division, interrupt dispatcher), so that those routines could name and verify firmware code?

## Method

287 library assembly files assembled (155 libdsp files and 132 libc/libcc files). Ten libdsp files did not assemble standalone: they need a macro such as `CFFT`, or use instructions the 21489 rejects. Every executable section was cut into 8-byte windows at every parcel offset (windows with fewer than 3 distinct bytes dropped: 13,952 libdsp windows, 12,869 libc/libcc windows) and each window was searched byte for byte in the concatenated images. A control with the windows xor-ed by `0x5A` gives the chance rate.

## Findings

| Set | Windows | Hits (8 bytes) |
|---|---|---|
| libdsp assembly | 13,952 | 0 |
| libc and libcc assembly | 12,869 | 7 (1 to 2 per file, only in 7 files, no run of consecutive windows) |
| control (xor 0x5A) | | 0 |

The 7 libc hits are single windows of common instruction pairs, not routines.

## Implications

* The DSP images do not contain ADI library routines assembled like this: no FFT, biquad, FIR, division or interrupt dispatcher from the CCES library. The firmware's DSP code is Clavia's own, so there is no ADI source to name or verify it with.
* Not excluded: routines built with other options (`-O`, other silicon-revision workarounds, VISA versus ISA), C library routines compiled from the `.c` files, and the ten libdsp files that did not assemble.

## Follow-ups

* Compile the libdsp C sources (`cc21k -O -proc ADSP-21489`) and repeat only if a specific routine becomes interesting.
