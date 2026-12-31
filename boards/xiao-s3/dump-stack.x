/* S3 dump lab only. Keep all live data below the three possible RF banks. */
SECTIONS {
  .stack (NOLOAD) : ALIGN(16) {
    _stack_end = ABSOLUTE(.);
    _stack_end_cpu0 = ABSOLUTE(.);
    . = ABSOLUTE(0x3fcb0000);
    _stack_start = ABSOLUTE(.);
    _stack_start_cpu0 = ABSOLUTE(.);
  } > RWDATA
  .ring_banks 0x3fcb0000 (NOLOAD) : {
    _ring_start = ABSOLUTE(.);
    . += 0x20000;
    _ring_end = ABSOLUTE(.);
  } > RWDATA
  .dump_window 0x3fcd0000 (NOLOAD) : {
    _dump_start = ABSOLUTE(.);
    . += 0x4040;
    _dump_end = ABSOLUTE(.);
  } > RWDATA
}
ASSERT(_ring_start == _stack_start && _ring_end == _dump_start, "bad ring boundaries")
ASSERT(_stack_start == 0x3fcb0000, "bad dump stack ceiling")
ASSERT(_slos_split <= 0x403a0000, "dump instruction alias")
ASSERT(_dump_start == 0x3fcd0000 && _dump_end == 0x3fcd4040 && _dump_end <= 0x3fcdb700, "bad dump window")
ASSERT(SIZEOF(.dram2_uninit.bss) == 0 && SIZEOF(.dram2_uninit) == 0, "dump DRAM2 overlap")
