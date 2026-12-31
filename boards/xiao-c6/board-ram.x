/* ROM RAM download. No code or data mapped to flash. */
INCLUDE "esp_hal_config.x"
INCLUDE "memory.x"
REGION_ALIAS("ROTEXT", RAM);
REGION_ALIAS("RWTEXT", RAM);
REGION_ALIAS("RODATA", RAM);
REGION_ALIAS("RWDATA", RAM);
REGION_ALIAS("RTC_FAST_RWTEXT", RTC_FAST);
REGION_ALIAS("RTC_FAST_RWDATA", RTC_FAST);
PROVIDE(interrupt0 = DefaultHandler);
SECTIONS {
  INCLUDE "rwtext.x"
  INCLUDE "rwdata.x"
}
INCLUDE "rodata.x"
SECTIONS {
  INCLUDE "esp_hal_init_sections.x"
  .text : ALIGN(4) {
    INCLUDE "text_init.x"
    *(.literal .text.__post_init .text.__pre_init)
    *(.literal.* .text .text.*)
    . = ALIGN(4);
  } > ROTEXT
}
/* espflash 4.7.0 honors the physical load address. LP reset is at +128.
   LpCore::new clears LP RAM, so copy this section only after stopping LP. */
SECTIONS {
  .lp 0x50000080 : {
    KEEP(*(.lp.boot))
    KEEP(*(.lp.worker))
    . = ALIGN(4);
  } > RTC_FAST AT> RAM
  _lp_image = LOADADDR(.lp);
  _lp_size = SIZEOF(.lp);
  .stack (NOLOAD) : ALIGN(16) {
    _stack_end = ABSOLUTE(.);
    _stack_end_cpu0 = ABSOLUTE(.);
    . = 0x40820000;
    _stack_start = ABSOLUTE(.);
    _stack_start_cpu0 = ABSOLUTE(.);
  } > RAM
  .reserved (NOLOAD) : {
    _reserve_start = ABSOLUTE(.);
    . += 0x40000;
    _reserve_end = ABSOLUTE(.);
  } > RAM
}
INCLUDE "rtc_fast.x"
ASSERT(_lp_image + _lp_size <= _stack_end, "LP image overlaps HP stack")
ASSERT(_lp_size > 0 && _lp_size < 0x0f80, "LP body exceeds code area")
ASSERT(_reserve_start == 0x40820000 && _reserve_end == 0x40860000, "bad bank reservation")
ASSERT(SIZEOF(.rtc_fast.text)+SIZEOF(.rtc_fast.data)+SIZEOF(.rtc_fast.bss)+SIZEOF(.rtc_fast.persistent)==0, "LP RAM exclusively owned")
INCLUDE "dram2.x"
INCLUDE "metadata.x"
INCLUDE "eh_frame.x"
_dram_data_start = ABSOLUTE(ADDR(.rwtext) + SIZEOF(.rwtext));
INCLUDE "hal-defaults.x"
INCLUDE "esp_idf_boot.x"
ASSERT(_stack_start - _stack_end >= 16384, "stack below 16 KiB")
ASSERT(_stack_start % 16 == 0, "stack alignment")
