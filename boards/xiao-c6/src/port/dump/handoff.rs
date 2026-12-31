use super::{
    _reserve_start, CTRL, DONE, ENABLE, MARK, SOURCE, SeqCst, WORDS, fence, now, read, write,
};
fn cursor() -> u32 {
    read(SOURCE) & 16383
}
fn select(owner: u32, mask: u8) {
    // SAFETY: exclusive startup. Only the two reserved regions may be selected.
    assert!(matches!(mask, 0 | 2 | 4));
    let hp = unsafe { &*esp32c6::HP_SYS::ptr() };
    fence(SeqCst);
    hp.sram_usage_conf()
        .modify(|_, w| unsafe { w.sram_usage().bits(mask) });
    fence(SeqCst);
    assert_eq!(
        hp.sram_usage_conf().read().bits(),
        owner | (u32::from(mask) << 8)
    );
}
const _: () = assert!(MARK == slos_rt::handoff::MARK);
const CONFIG: u32 = (1 << 17) | (3 << 15) | 16384;
use slos_rt::handoff::{TARGET, retire};
fn stream(owner: u32, row: &mut [u32; 17], goal: u32) -> Result<(), u32> {
    let mut first = 0;
    let mut filter = slos_rt::handoff::Filter::default();
    let mut prev = None;
    let mut changes = 0;
    let mut blocks = 0;
    select(owner, 2);
    let mut last = now();
    let start = last;
    write(CTRL, CONFIG | ENABLE);
    for i in 0..goal {
        let mut sampled = cursor();
        while (sampled.wrapping_sub(first) & 16383) < TARGET {
            if now() - last >= 900 {
                return Err(1);
            }
            sampled = cursor();
        }
        let final_step = i + 1 == goal;
        if final_step {
            write(CTRL, 0);
            select(owner, 0)
        } else {
            select(owner, if i & 1 == 0 { 4 } else { 2 })
        }
        let t = now();
        row[4] = (t - start) as u32;
        if t - last >= 900 {
            return Err(2);
        }
        last = t;
        // SAFETY: handoff read back after a fence. Only the detached 64 KiB
        // at 0x40820000 or 0x40840000 is borrowed, only until the next poll.
        let ptr = core::ptr::addr_of_mut!(_reserve_start).cast::<u32>();
        let bank = unsafe { &mut *ptr.add((i as usize & 1) * 2 * WORDS).cast::<[u32; WORDS]>() };
        let [count, end, any, delta] = retire(
            &mut filter,
            &mut |pair| {
                changes += u32::from(prev.is_some_and(|p| p != pair));
                prev = Some(pair);
                blocks += 1;
            },
            bank,
            first,
            sampled,
        )
        .ok_or(3u32)?;
        row[2] += 1;
        row[3] += count;
        row[5] = row[5].min(count);
        row[6] = row[6].max(count);
        row[11] += u32::from(delta & 1023 != 0 && delta >> 10 != 0);
        row[12] += u32::from(any != 0);
        row[13] += u32::from(end < first);
        row[14] = end;
        if delta != 0 && (delta & 1023 == 0 || delta >> 10 == 0) {
            return Err(4);
        }
        let edge = end + 16384 - sampled;
        let edge = (edge + 16) & 16383;
        row[9] = row[9].min(edge);
        row[10] = row[10].max(edge);
        first = end;
        let cost = (now() - t) as u32;
        row[7] = row[7].max(cost);
        if cost >= TARGET / 16 {
            return Err(5);
        }
        if !final_step {
            let advance = cursor().wrapping_sub(end) & 16383;
            row[8] = row[8].min(TARGET.saturating_sub(advance));
            if !(16..TARGET).contains(&advance) {
                return Err(5);
            }
        }
    }
    if blocks * 1024 + filter.pending() != row[3] {
        return Err(7);
    }
    row[9] |= blocks << 8;
    row[10] |= changes << 8;
    Ok(())
}
pub(super) fn transfer(owner: u32, row: &mut [u32; 17]) {
    write(CTRL, CONFIG | DONE);
    write(CTRL, CONFIG);
    assert_eq!(read(CTRL) & 0x7ffff, CONFIG);
    let mode = row[12];
    let flags = 16
        | (u32::from(!matches!(mode, 70 | 85)) * 96)
        | (u32::from(matches!(mode, 77..=83)) << 28)
        | (u32::from(matches!(mode, 78..=83)) << 27);
    assert_eq!(row[13], flags);
    assert_eq!(row[16], 0x7f7f);
    *row = [
        mode, row[15], 0, 0, 0, 16384, 0, 0, 16384, 16384, 0, 0, 0, 0, 0, 0, row[14],
    ];
    let result = stream(owner, row, if matches!(mode, 79 | 80) { 1024 } else { 64 });
    write(CTRL, 0);
    assert_eq!(read(CTRL) & ENABLE, 0);
    select(owner, 0);
    row[15] = result.err().unwrap_or(0);
    // Repeat the same estimator after sustained activity, with RX still enabled.
    let [_, status, elapsed, activity, span] = super::sense::measure(mode);
    if [status, activity, span] != [16, 0, 0x7f7f]
        || !(2000..=2010).contains(&elapsed)
        || !(2000..=2010).contains(&row[16])
    {
        row[15] |= 0x100
    }
    row[16] |= elapsed << 16;
}
pub(super) fn finish(row: &mut [u32; 17]) {
    let ptr = core::ptr::addr_of_mut!(_reserve_start).cast::<u32>();
    // SAFETY: dump stopped, all reserved RAM belongs to HP again.
    for i in 0..4 * WORDS {
        let p = unsafe { ptr.add(i) };
        if unsafe { p.read_volatile() } != MARK && row[15] == 0 {
            row[15] = 6
        }
        unsafe { p.write_volatile(0) }
    }
    for i in 0..4 * WORDS {
        assert_eq!(unsafe { ptr.add(i).read_volatile() }, 0);
    }
}
