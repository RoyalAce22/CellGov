# The RSX command stream

The facts of the RSX command-stream forms and methods that libgcm puts
in a command buffer. They come from captures on the reference console.
The items of `cellgov_ps3_abi::hw::rsx` point here.
[../README.md](../README.md) gives the form of a page.

## The command headers

| Fact | Citation |
| --- | --- |
| The console executes each header form from libgcm's command buffer: a method header, a non-increment header, the old and the new JUMP, a CALL with its RETURN, and the count at bit 18. | `rsx_fifo_forms` |
| A non-increment `NV406E_SET_REFERENCE` of three words leaves the third word in the reference register. | `rsx_fifo_forms` |

## The semaphore methods

| Fact | Citation |
| --- | --- |
| An `NV406E_SEMAPHORE_ACQUIRE` at the value that the label holds lets the stream continue. | `rsx_fifo_forms` |
| The capture does not show an `NV406E_SEMAPHORE_ACQUIRE` that blocks. | `rsx_fifo_forms` |
| An `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE` of 0x11223344 reads back as 0x11443322. | `rsx_fifo_forms` |

## The report methods

| Fact | Citation |
| --- | --- |
| The driver-info block holds `CONTEXT_DMA_REPORT_LOCATION_LOCAL` after `CONTEXT_DMA_SEMAPHORE_RW` and `CONTEXT_DMA_SEMAPHORE_R`. | `lv2_rsx_answers` |
| An `NV4097_GET_REPORT` with `ZPASS_PIXEL_CNT` (1) in the top byte over index 1 (offset 0x10) gets its record at report index 1. | `rsx_semaphore_post` |
