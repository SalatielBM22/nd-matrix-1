.section/pm seg_pmco;
.global _probe_entry;
.global _probe_exit;
.extern _test_simd;
.extern _test_nosimd;
_probe_entry:
    i7 = 0xb3000; i6 = i7;
    m5 = 0; m6 = 1; m7 = -1; m13 = 0; m14 = 1; m15 = -1;
    cjump _test_simd (db);
    dm(i7,m7) = r2;
    dm(i7,m7) = .ret_a-1;
.ret_a:
    modify(i7,2);
    cjump _test_nosimd (db);
    dm(i7,m7) = r2;
    dm(i7,m7) = .ret_b-1;
.ret_b:
    modify(i7,2);
_probe_exit:
    nop;
    nop;
.probe_entry.end:
