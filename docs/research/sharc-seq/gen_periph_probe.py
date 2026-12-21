"""Peripheral probes P1 to P8 for the ADSP-21573 functional simulator (SC57x system MMRs).

usage: python gen_periph_probe.py <outdir>   -> <outdir>/periph.asm, periph.c, periph.json (names)

One core program, run once on `('ChipFactory Simulator', 'ADSP-21573 Functional-Sim', 'ADSP-21573')`
(`periph_probe.py` builds, runs and writes `periph_measured.txt`). Addresses are the register addresses
of the CCES 2.12.1 ADSP-21573 header (read for confirmation only, nothing copied).

  P1  L2 at 0x20004000 / 0x20008000 / 0x200FFFFC / 0x20100000, core word access
  P2  SEC0 raise / CSTAT / CPND / CSID twice, IRPTL; two sources with different priority; a disabled one
  P3  SEC0_END, CSID after it
  P4  MDMA0 (DMA8 source, DMA9 destination) register-mode copy, STAT / ADDR_CUR / XCNT_CUR / CFG, INT variant
  P5  the same with TWOD (X = 2, XMOD = 0xA0, Y = 3, YMOD = -0x9C) into a pre-filled destination
  P6  TRU: SSR read-back, TWAIT destination released by TRU0_MTR, and by the source's TRIG
  P4c descriptor-list MDMA0 (FLOW = 4, NDSIZE 2/3/4): element count of a descriptor, STAT / DSCPTR_CUR / XMOD after the list
  P6b peek-port analogue: MDMA1 source in list mode with TWAIT, a TRIG from MDMA0 overwrites the descriptor's ADDRSTART slot: fetched before the trigger?
  P7  SPI2 (0x31044000), SPI0/SPI1 as controls: reset values, the ORG Core1 init write/read-back, CTL.EN, TFIFO, STAT
  P8  reset values of RCU0, CGU0, DMA8, SEC0, TRU0
"""
import json
import os
import sys

SEC = 0x31089000
TRU = 0x3108A000
RCU = 0x3108C000
SPI2, SPI1, SPI0 = 0x31044000, 0x31043000, 0x31042000
SPI_REGS = [('CTL', 0x04), ('RXCTL', 0x08), ('TXCTL', 0x0C), ('CLK', 0x10), ('DLY', 0x14), ('SLVSEL', 0x18),
            ('RWC', 0x1C), ('RWCR', 0x20), ('TWC', 0x24), ('TWCR', 0x28), ('IMSK', 0x30), ('STAT', 0x40)]
CGU = 0x3108D000
D8 = 0x310A7000
D9 = 0x310A7080
L2_SRC, L2_DST = 0x20004000, 0x20008000
# DMA CFG bits (CCES header BITP_DMA_CFG_*): EN 0, WNR 1, PSIZE 4, MSIZE 8, FLOW 12, TWAIT 15, NDSIZE 16, INT 20, TRIG 22, TWOD 26
EN, WNR, TWAIT, INT_X, TRIG, TWOD = 1, 2, 1 << 15, 1 << 20, 1 << 22, 1 << 26
WORD = 0x220  # PSIZE 2, MSIZE 2 (4 bytes), the value of the earlier interactive P4 run (0x221 / 0x223)
DMA_REGS = [('DSCPTR_NXT', 0x00), ('ADDRSTART', 0x04), ('CFG', 0x08), ('XCNT', 0x0C), ('XMOD', 0x10),
            ('YCNT', 0x14), ('YMOD', 0x18), ('DSCPTR_CUR', 0x24), ('ADDR_CUR', 0x2C), ('STAT', 0x30),
            ('XCNT_CUR', 0x34), ('YCNT_CUR', 0x38)]
D18 = 0x310A7100
D19 = 0x310A7180
DESC = 0x2000A000
LIST = 4 << 12
MDMA_TRU = dict(src_master=48, dst_slave=87)   # TRGM_SYS_MDMA0_SRC, TRGS_SYS_MDMA0_DST


class Gen(object):
    def __init__(self):
        self.asm = ['/* peripheral probe for ADSP-21573 */', '#include <asm_sprt.h>', '.section/dm seg_dmda;', '.global _out;',
                    '.var _out[%d];', '.section/pm seg_pmco;', '.global probe.;', '.global _probe_exit;', 'probe.:',
                    '    leaf_entry;']
        self.names = []

    def emit(self, *lines):
        self.asm += ['    ' + l for l in lines]

    def nops(self, n=24):
        self.emit(*['nop;'] * n)

    def wr(self, addr, val):
        self.emit('r0 = 0x%X;' % (val & 0xFFFFFFFF), 'dm(0x%X) = r0;' % addr)

    def rd(self, addr, name):
        self.emit('r0 = dm(0x%X);' % addr, 'dm(_out + %d) = r0;' % len(self.names))
        self.names.append(name)

    def rd_sys(self, reg, name):
        self.emit('r0 = %s;' % reg, 'dm(_out + %d) = r0;' % len(self.names))
        self.names.append(name)

    def dma_dump(self, base, ch, tag):
        for n, off in DMA_REGS:
            self.rd(base + off, '%s.%s.%s' % (tag, ch, n))

    def finish(self, outdir):
        n = len(self.names) + 1
        self.emit('r0 = 0xD0E5;', 'dm(_out + %d) = r0;' % len(self.names))
        self.asm += ['_probe_exit:', '    nop;', '    leaf_exit;', '.probe..end:']
        self.asm[self.asm.index('.var _out[%d];')] = '.var _out[%d];' % n
        os.makedirs(outdir, exist_ok=True)
        open(os.path.join(outdir, 'periph.asm'), 'w').write('\n'.join(self.asm) + '\n')
        open(os.path.join(outdir, 'periph.c'), 'w').write('extern void probe(void);\nint main(void) { probe(); return 0; }\n')
        json.dump(dict(n_words=n, names=self.names), open(os.path.join(outdir, 'periph.json'), 'w'))
        return n


def fill(g, base, words, start):
    for i in range(words):
        g.wr(base + 4 * i, start + i)


def mdma(g, tag, cfg_src, cfg_dst, xcnt, xmod, ycnt=0, ymod=0, wait=24):
    """Programs DMA8 (source) and DMA9 (destination) in register mode and dumps both blocks."""
    for base, ch, cfg, addr in ((D8, 'src', cfg_src, L2_SRC), (D9, 'dst', cfg_dst, L2_DST)):
        g.wr(base + 0x00, 0)
        g.wr(base + 0x04, addr)
        g.wr(base + 0x0C, xcnt)
        g.wr(base + 0x10, xmod)
        g.wr(base + 0x14, ycnt)
        g.wr(base + 0x18, ymod)
    g.wr(D8 + 0x08, cfg_src)
    g.wr(D9 + 0x08, cfg_dst)
    g.nops(wait)
    g.dma_dump(D8, 'src', tag)
    g.dma_dump(D9, 'dst', tag)


def build():
    g = Gen()
    # P8 reset values first (before anything is written)
    for nm, a in (('RCU0_CTL', RCU), ('RCU0_STAT', RCU + 4), ('RCU0_CRCTL', RCU + 8), ('RCU0_CRSTAT', RCU + 0xC),
                  ('RCU0_MSG', RCU + 0x6C), ('CGU0_CTL', CGU), ('CGU0_PLLCTL', CGU + 4), ('CGU0_STAT', CGU + 8),
                  ('CGU0_DIV', CGU + 0xC), ('SEC0_GCTL', SEC), ('SEC0_GSTAT', SEC + 4), ('SEC0_CCTL1', SEC + 0x440),
                  ('SEC0_CSTAT1', SEC + 0x444), ('SEC0_CPND1', SEC + 0x448), ('SEC0_CSID1', SEC + 0x45C),
                  ('SEC0_SCTL69', SEC + 0xA28), ('SEC0_SSTAT69', SEC + 0xA2C), ('TRU0_SSR0', TRU), ('TRU0_SSR87', TRU + 0x15C),
                  ('TRU0_GCTL', TRU + 0x7F4), ('DMA8_STAT', D8 + 0x30), ('DMA8_CFG', D8 + 0x08), ('DMA9_STAT', D9 + 0x30)):
        g.rd(a, 'p8.' + nm)
    g.rd_sys('irptl', 'p8.IRPTL')
    # P1 L2
    g.wr(0x20004000, 0x12345678)
    g.rd(0x20004000, 'p1.rb_4000')
    g.wr(0x20008000, 0x9ABCDEF0)
    g.rd(0x20008000, 'p1.rb_8000')
    g.rd(0x20004000, 'p1.rb_4000_again')
    g.wr(0x200FFFFC, 0xCAFEF00D)
    g.rd(0x200FFFFC, 'p1.rb_top')
    g.wr(0x20100000, 0x0BADBEEF)
    g.rd(0x20100000, 'p1.rb_above')
    g.rd(0x20008100, 'p1.never_written')
    # P2 / P3 SEC
    g.rd_sys('irptl', 'p2.irptl_before')
    g.wr(SEC, 1)
    g.wr(SEC + 0x440, 1)
    g.wr(SEC + 0xA28, 0x01000005)
    g.wr(SEC + 0x8, 69)
    g.nops(16)
    for nm, a in (('CSTAT1', SEC + 0x444), ('CPND1', SEC + 0x448), ('CSID1', SEC + 0x45C), ('CSID1b', SEC + 0x45C),
                  ('SSTAT69', SEC + 0xA2C), ('GSTAT', SEC + 4)):
        g.rd(a, 'p2.' + nm)
    g.rd_sys('irptl', 'p2.irptl_after')
    g.wr(SEC + 0xC, 69)
    g.nops(16)
    for nm, a in (('CSTAT1', SEC + 0x444), ('CPND1', SEC + 0x448), ('CSID1', SEC + 0x45C), ('CSID1b', SEC + 0x45C),
                  ('SSTAT69', SEC + 0xA2C)):
        g.rd(a, 'p3.after_end.' + nm)
    # two sources: 70 priority 0, 71 priority 1 (SCTL bits 15:8); raise 71 first, then 70
    g.wr(SEC + 0xA30, 0x01000005)
    g.wr(SEC + 0xA38, 0x01000105)
    g.wr(SEC + 0x8, 71)
    g.wr(SEC + 0x8, 70)
    g.nops(16)
    g.rd(SEC + 0x448, 'p2.two.CPND1')
    g.rd(SEC + 0x45C, 'p2.two.CSID1_first')
    g.wr(SEC + 0xC, 70)
    g.nops(16)
    g.rd(SEC + 0x45C, 'p3.two.CSID1_after_end70')
    g.rd(SEC + 0x448, 'p3.two.CPND1_after_end70')
    g.wr(SEC + 0xC, 71)
    g.nops(16)
    g.rd(SEC + 0x45C, 'p3.two.CSID1_after_end71')
    g.rd(SEC + 0x444, 'p3.two.CSTAT1_after_end71')
    g.wr(SEC + 0xC, 70)
    g.nops(16)
    for nm, a in (('CSTAT1', SEC + 0x444), ('CPND1', SEC + 0x448), ('CSID1', SEC + 0x45C), ('SSTAT70', SEC + 0xA34),
                  ('SSTAT71', SEC + 0xA3C)):
        g.rd(a, 'p3.all_ended.' + nm)
    # a source without SEN (IEN only) raised: does it pend?
    g.wr(SEC + 0xA40, 0x01000004)
    g.wr(SEC + 0x8, 72)
    g.nops(16)
    g.rd(SEC + 0x448, 'p2.disabled.CPND1')
    g.rd(SEC + 0x45C, 'p2.disabled.CSID1')
    g.rd(SEC + 0xA44, 'p2.disabled.SSTAT72')
    g.rd(SEC + 0x444, 'p2.disabled.CSTAT1')
    # P4 MDMA, plain
    fill(g, L2_SRC, 8, 0xA5A50000)
    fill(g, L2_DST, 8, 0)
    mdma(g, 'p4a', WORD | EN, WORD | WNR | EN, 2, 4)
    for i in range(3):
        g.rd(L2_DST + 4 * i, 'p4a.dst%d' % i)
    # P4 with INT on X count
    fill(g, L2_DST, 8, 0)
    g.wr(D8 + 0x30, 1)
    g.wr(D9 + 0x30, 1)
    mdma(g, 'p4b', WORD | EN | INT_X, WORD | WNR | EN | INT_X, 2, 4)
    for i in range(3):
        g.rd(L2_DST + 4 * i, 'p4b.dst%d' % i)
    # write-1-clear of STAT.IRQDONE
    g.wr(D9 + 0x30, 1)
    g.nops(8)
    g.rd(D9 + 0x30, 'p4b.dst.STAT_after_w1c')
    # P5 2D: X = 2, XMOD = 0xA0, Y = 3, YMOD = -0x9C
    fill(g, L2_SRC, 128, 0x1000)
    fill(g, L2_DST, 128, 0xEEEE0000)
    mdma(g, 'p5', WORD | EN | TWOD, WORD | WNR | EN | TWOD, 2, 0xA0, 3, (-0x9C) & 0xFFFFFFFF)
    for i in range(128):
        g.rd(L2_DST + 4 * i, 'p5.dst%d' % i)
    # P5b: X = 2, XMOD = 4, Y = 3, YMOD = 0x1C: where does row 2 start?
    fill(g, L2_SRC, 64, 0x2000)
    fill(g, L2_DST, 64, 0xEEEE0000)
    mdma(g, 'p5b', WORD | EN | TWOD, WORD | WNR | EN | TWOD, 2, 4, 3, 0x1C)
    for i in range(32):
        g.rd(L2_DST + 4 * i, 'p5b.dst%d' % i)
    # P6 TRU: SSR read-back, then TWAIT destination released by MTR
    g.wr(TRU + 4 * MDMA_TRU['dst_slave'], MDMA_TRU['src_master'])
    g.rd(TRU + 4 * MDMA_TRU['dst_slave'], 'p6.SSR87_readback')
    g.wr(TRU + 0x7F4, 1)
    g.rd(TRU + 0x7F4, 'p6.GCTL_readback')
    fill(g, L2_SRC, 8, 0x77770000)
    fill(g, L2_DST, 8, 0)
    # destination armed with TWAIT, source plain: does the copy wait?
    for base, addr, cfg in ((D8, L2_SRC, WORD | EN), (D9, L2_DST, WORD | WNR | EN | TWAIT)):
        g.wr(base + 0x00, 0)
        g.wr(base + 0x04, addr)
        g.wr(base + 0x0C, 2)
        g.wr(base + 0x10, 4)
        g.wr(base + 0x14, 0)
        g.wr(base + 0x18, 0)
        g.wr(base + 0x08, cfg)
    g.nops(24)
    g.rd(L2_DST, 'p6.twait.dst0_before')
    g.rd(D9 + 0x30, 'p6.twait.STAT_before')
    g.rd(D9 + 0x34, 'p6.twait.XCNT_CUR_before')
    g.wr(TRU + 0x7E0, MDMA_TRU['src_master'])   # TRU0_MTR: request master 48
    g.nops(24)
    g.rd(L2_DST, 'p6.twait.dst0_after_mtr')
    g.rd(D9 + 0x30, 'p6.twait.STAT_after_mtr')
    g.rd(D9 + 0x34, 'p6.twait.XCNT_CUR_after_mtr')
    # source with TRIG: finishing the source fires master 48 into the TWAIT destination
    g.wr(D9 + 0x08, 0)
    g.wr(D8 + 0x08, 0)
    fill(g, L2_DST, 8, 0)
    for base, addr, cfg in ((D8, L2_SRC, WORD | EN | TRIG), (D9, L2_DST, WORD | WNR | EN | TWAIT)):
        g.wr(base + 0x00, 0)
        g.wr(base + 0x04, addr)
        g.wr(base + 0x0C, 2)
        g.wr(base + 0x10, 4)
        g.wr(base + 0x08, cfg)
    g.nops(32)
    g.rd(L2_DST, 'p6.trig.dst0')
    g.rd(D9 + 0x30, 'p6.trig.STAT')
    g.rd(D8 + 0x30, 'p6.trig.src_STAT')
    p4c(g)
    p6b(g)
    p7(g)
    return g


def p4c(g):
    """P4c: descriptor lists on MDMA0. Each descriptor is `[next, ADDRSTART, CFG, XCNT, XMOD]`; its fifth word is a poison XMOD (8) while the
    channel register holds XMOD = 4, so a destination stride of 8 shows that word was fetched. Variants: `single` (one descriptor, FLOW 0),
    `int` (the same with CFG.INT), `chain` (two units, the first hands over with the list flow and NDSIZE), for NDSIZE 2, 3, 4."""
    g.wr(TRU + 0x7F4, 1)
    for var, nd in (('single', 3), ('int', 3), ('chain', 2), ('chain', 3), ('chain', 4)):
        tag = 'p4c.%s%d' % (var, nd)
        fill(g, L2_SRC, 16, 0xC0DE0000 + (nd << 8))
        fill(g, L2_SRC + 0x20, 8, 0xC0DF0000 + (nd << 8))
        fill(g, L2_DST, 16, 0xEEEE0000)
        fill(g, L2_DST + 0x20, 8, 0xEEEE0000)
        for k, (base, wnr, mem) in enumerate(((D8, 0, L2_SRC), (D9, WNR, L2_DST))):
            d0, d1 = DESC + 0x100 * k, DESC + 0x100 * k + 0x20
            nxt = ((nd << 16) | LIST) if var == 'chain' else 0
            irq = INT_X if var != 'single' else 0
            for a, w in ((d0, d1), (d0 + 4, mem), (d0 + 8, WORD | wnr | EN | nxt | irq), (d0 + 12, 2), (d0 + 16, 8),
                         (d1, 0), (d1 + 4, mem + 0x20), (d1 + 8, WORD | wnr | EN), (d1 + 12, 2), (d1 + 16, 8)):
                g.wr(a, w)
            g.wr(base + 0x30, 1)
            for off, w in ((0x04, 0), (0x0C, 0), (0x10, 4), (0x14, 0), (0x18, 0), (0x00, d0)):
                g.wr(base + off, w)
        g.wr(D8 + 0x08, WORD | EN | (nd << 16) | LIST)
        g.wr(D9 + 0x08, WORD | WNR | EN | (nd << 16) | LIST)
        g.nops(400)
        g.dma_dump(D8, 'src', tag)
        g.dma_dump(D9, 'dst', tag)
        g.rd(D9 + 0x28, tag + '.dst.DSCPTR_PRV')
        for i in range(3):
            g.rd(L2_DST + 4 * i, '%s.dst%d' % (tag, i))
        for i in range(3):
            g.rd(L2_DST + 0x20 + 4 * i, '%s.u2dst%d' % (tag, i))
        g.wr(D8 + 0x08, 0)
        g.wr(D9 + 0x08, 0)


def p6b(g):
    """P6b: the peek-port analogue. TX = MDMA1 (DMA18 reads, DMA19 writes) with a one-word list descriptor `[0, ADDRSTART, CFG with TWAIT, 1]`
    armed first; RX = MDMA0 copies a new address into the descriptor's ADDRSTART slot and fires its TRIG (master 49 -> slave 88).
    `buf0` is what ADDRSTART holds when the descriptor is armed, `buf1` what the RX unit writes: the word that reaches DMA19's destination says
    whether the descriptor was fetched before or after the trigger."""
    buf0, buf1, slot = 0x2000C000, 0x2000C100, 0x2000B004
    g.wr(buf0, 0xAAAA0000)
    g.wr(buf1, 0xBBBB0000)
    fill(g, L2_DST, 4, 0)
    g.wr(TRU + 4 * 88, 49)
    g.rd(TRU + 4 * 88, 'p6b.SSR88_readback')
    for a, w in ((0x2000B000, 0), (slot, buf0), (0x2000B008, WORD | EN | TWAIT), (0x2000B00C, 1)):
        g.wr(a, w)
    g.wr(L2_SRC, buf1)
    for a, w in ((D19 + 0x00, 0), (D19 + 0x04, L2_DST), (D19 + 0x0C, 1), (D19 + 0x10, 4), (D19 + 0x14, 0), (D19 + 0x18, 0),
                 (D18 + 0x04, 0), (D18 + 0x0C, 0), (D18 + 0x10, 4), (D18 + 0x14, 0), (D18 + 0x18, 0), (D18 + 0x00, 0x2000B000)):
        g.wr(a, w)
    g.wr(D19 + 0x08, WORD | WNR | EN)
    g.wr(D18 + 0x08, WORD | EN | (3 << 16) | LIST)
    g.nops(48)
    g.rd(D18 + 0x2C, 'p6b.armed.ADDR_CUR')
    g.rd(D18 + 0x08, 'p6b.armed.CFG')
    g.rd(D18 + 0x30, 'p6b.armed.STAT')
    g.rd(D18 + 0x04, 'p6b.armed.ADDRSTART')
    g.rd(L2_DST, 'p6b.armed.dst0')
    for a, w in ((D8 + 0x00, 0), (D8 + 0x04, L2_SRC), (D8 + 0x0C, 1), (D8 + 0x10, 4), (D8 + 0x14, 0), (D8 + 0x18, 0),
                 (D9 + 0x00, 0), (D9 + 0x04, slot), (D9 + 0x0C, 1), (D9 + 0x10, 4), (D9 + 0x14, 0), (D9 + 0x18, 0),
                 (D8 + 0x08, WORD | EN), (D9 + 0x08, WORD | WNR | EN | TRIG)):
        g.wr(a, w)
    g.nops(64)
    g.rd(slot, 'p6b.slot_after')
    g.rd(L2_DST, 'p6b.after.dst0')
    g.rd(D18 + 0x30, 'p6b.after.STAT')
    g.rd(D18 + 0x2C, 'p6b.after.ADDR_CUR')
    g.rd(D19 + 0x30, 'p6b.after.dst_STAT')
    g.rd(D9 + 0x30, 'p6b.after.rx_dst_STAT')


def p7(g):
    """P7: SPI2 reset values, the ORG Core1 init sequence (read back), CTL.EN, TFIFO writes, STAT; SPI0 and SPI1 reset as controls."""
    for tag, base in (('spi2', SPI2), ('spi1', SPI1), ('spi0', SPI0)):
        for n, off in SPI_REGS:
            g.rd(base + off, 'p7.reset.%s.%s' % (tag, n))
    for off, val in ((0x04, 0x6510), (0x08, 0x10), (0x0C, 0x110), (0x1C, 1), (0x20, 1), (0x24, 3), (0x28, 3)):
        g.wr(SPI2 + off, val)
    for n, off in SPI_REGS:
        g.rd(SPI2 + off, 'p7.init.spi2.%s' % n)
    g.wr(SPI2 + 0x04, 0x6511)
    g.nops(8)
    g.rd(SPI2 + 0x04, 'p7.en.CTL')
    g.rd(SPI2 + 0x40, 'p7.en.STAT')
    g.wr(SPI2 + 0x58, 0xCAFEBABE)
    g.wr(SPI2 + 0x58, 0xCAFEBABE)
    g.nops(16)
    g.rd(SPI2 + 0x40, 'p7.tfifo.STAT')
    g.rd(SPI2 + 0x58, 'p7.tfifo.TFIFO_read')
    g.rd(SPI2 + 0x50, 'p7.rfifo.RFIFO_read')
    g.wr(SPI2 + 0x40, 0xFFFFFFFF)
    g.nops(8)
    g.rd(SPI2 + 0x40, 'p7.w1c.STAT')
    g.wr(SPI1 + 0x04, 0x6510)
    g.rd(SPI1 + 0x04, 'p7.ctl.spi1_readback')
    for off in (0x00, 0x2C, 0x60, 0x7C, 0xFC):   # unlisted offsets inside the 0x100 window
        g.rd(SPI2 + off, 'p7.window.spi2_0x%X' % off)
    g.wr(SPI2 + 0x1C, 0x5A5A5A5A)
    g.rd(SPI2 + 0x1C, 'p7.rwc_readback_5a')
    g.wr(SPI2 + 0x100, 0x0BADBEEF)
    g.rd(SPI2 + 0x100, 'p7.above.spi2_0x100')


def main(outdir):
    g = build()
    print(g.finish(outdir))


if __name__ == '__main__':
    main(sys.argv[1])
