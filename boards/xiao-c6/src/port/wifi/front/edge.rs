//! Only issue the ADC edges before arming RX. Keep the paired control timed.
use super::super::{EDGE_BASE as BASE, RX_CTL, Row, now, read as mac};
use super::{CLOCK, change, delay, power, read};
use slos_rt::c6_edge::{MASK, STEPS, initial};

fn stopped() -> bool {
    mac(RX_CTL) == 0 && power().rf_pwc().read().bits() >> 28 == 14
}

pub(in crate::port::wifi) fn start(r: &mut Row) -> bool {
    if r[20] == 0 {
        return true;
    }
    if !stopped() || !matches!(r[88], 23 | 24) {
        return false;
    }
    let apply = r[88] == if cfg!(feature = "flip6-lab") { 23 } else { 24 };
    let before = read(CLOCK);
    if !initial(before) || read(CLOCK) != before {
        return false;
    }
    r[BASE] = before;
    let mut ok = true;
    for (j, step) in STEPS.into_iter().enumerate() {
        if !stopped() || read(CLOCK) != r[BASE + j] {
            ok = false;
            break;
        }
        if apply {
            change(CLOCK, MASK, step);
            r[BASE + 9] += 1;
        }
        let tick = now();
        let observed = read(CLOCK);
        r[BASE + 1 + j] = observed;
        if j < 2 {
            delay(1);
            let dt = now() - tick;
            r[BASE + 4 + j] = dt as u32;
            ok &= (1..=20).contains(&dt);
        }
        if !ok || observed != before | if apply { step } else { 0 } {
            ok = false;
            break;
        }
    }
    // A readback failure must still release our two bits before any RX.
    if !ok && apply && stopped() && read(CLOCK) & (1 << 31) == 0 {
        change(CLOCK, MASK, before);
    }
    ok && stopped() && read(CLOCK) == before
}

pub(in crate::port::wifi) fn poll(r: &mut Row) -> bool {
    if r[20] == 0 {
        return true;
    }
    r[BASE + 6] += 1;
    r[BASE + 7] |= read(CLOCK) ^ r[BASE];
    r[BASE + 7] == 0
}

pub(in crate::port::wifi) fn finish(r: &mut Row) {
    if r[20] != 0 {
        r[BASE + 8] = read(CLOCK);
        assert!(stopped() && r[BASE + 8] == r[BASE]);
    }
}
