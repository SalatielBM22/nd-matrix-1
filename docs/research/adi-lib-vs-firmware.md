# ADI runtime and DSP library assembly against the five DSP images

Checked: 2026-11-29; **repeated 2026-12-01 with the vendor Makefiles and the correct byte order (see "Update 2026-12-01": the first search compared the wrong byte order and its zero is void)**.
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

## Update 2026-12-01 (bean `ns4-zv6k`)

**Correction of the first search.** An object file stores VISA parcels big-endian; the flat SRAM images (and the loader streams) store them little-endian. The first search compared the object bytes as they were, so a match was impossible and its "0 hits" proved nothing. The conversion (swap the two bytes of each parcel; ISA `-nwc` words also reverse their three parcels) is checked two ways: the swapped bytes disassemble to the same instructions as `elfdump` of the object (`biquad.doj`, 20 of 20 instructions), and the ISA loader kernel `489_spi` built with `-nwc` hits the firmware boot kernel (232 of 555 windows, longest run 43; the misses are windows that hold a relocation field, which is zero in the object).

**Build.** `python tools/check_cces_libdsp.py build LIB CHIP OPT OUTDIR` runs the vendor `Makefile` of `libdsp_src`, `libc_src` or `libcc_src` from a temporary copy (`make.exe` of the install, headers linked), so every `-D` macro and `-char-size-8/32` flavour is built: the ten libdsp files that did not assemble standalone build, and so do the C sources (`-restrict-hardware-loops=3`, `-c89`, the vendor's own options). 0 build errors; the final `elfar` step fails on a temporary-file deletion, which does not matter here (the objects are what is searched).

**Search.** `python tools/check_cces_libdsp.py search OBJDIR IMAGE...` cuts every executable section into 8-byte windows at every parcel offset (windows with fewer than 3 distinct bytes dropped) and looks them up in the flat SRAM images of the five firmware DSP programs (FX, PNO, ORG both cores, SY1SY2, SMP).

| Library, chip, option | Objects | Windows | Hits | Longest run of consecutive hits | Controls (xor `0x5A` / wrong byte order) |
|---|---|---|---|---|---|
| libdsp, ADSP-21489, `-Os` (vendor release option) | 292 | 33,319 | 139 | 4 (`cvec{s,v}{add,sub}`) | 0 / 0 |
| libdsp, ADSP-21489, `-O` | 292 | 33,740 | 144 | 4 | 0 / 0 |
| libdsp, SC573 (SHARC+, `-O`: stand-in for the 2157x) | 353 | 44,624 | 166 | 4 | 0 / 0 |
| libc, ADSP-21489, `-Os` | 231 | 30,368 | 396 | 2 | 0 / 4 |
| libcc, ADSP-21489, `-Os` | 63 | 6,625 | 26 | 2 | 0 / 0 |

Reading: the hits are real (both controls are about 0) but short. A run of 4 consecutive windows is 5 parcels, about two to three instructions; the longest, in `cvecvadd`, is the `SIMD on; load; LCNTR loop` idiom that any complex-vector add starts with (occurs once in SY1SY2). No routine has a run of 8 or more windows (over about 22 bytes), so **no ADI library routine is in the firmware**, for the C sources, the macro-built files and the earlier assembly alike.

Not covered: windows that hold a relocation field (calls, absolute data addresses) are zero in the object and cannot match, so a routine whose only differences are the link-time addresses is found only through its relocation-free stretches; hand-written loops are mostly such stretches. Other compiler options (`-Ov100`, `-O1`, `-no-simd`, other silicon revisions) were not built, and 2157x code built for the real 21571 library (not installed: SC573 stands in) could differ in scheduling.

Derived facts only are recorded (object names, counts, run lengths); no firmware bytes or disassembly (D20, D128).

## Implications (update)

* The conclusion stands, now on a valid method: the DSP images contain no routine of the CCES libdsp, libc or libcc, so there is still no ADI source to name or verify firmware code with.
* The only overlap is idioms two or three instructions long, which say nothing about provenance.

## Follow-ups (update)

* Only if a specific routine becomes interesting: build it with `-Ov100` or `-O1`, or compare relocation-masked.
