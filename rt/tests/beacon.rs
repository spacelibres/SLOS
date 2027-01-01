use slos_rt::{
    beacon,
    c6_wifi::{matched49, target_beacon},
    wifi::append_fcs,
};

fn build(name: &[u8], tags: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 36];
    v[0] = 0x80;
    v[4..10].fill(255);
    v[10] = 2;
    v[16] = 2;
    v[32] = 100;
    v[34] = 1;
    v.extend([0, name.len() as u8]);
    v.extend(name);
    v.extend([1, 1, 0x82]);
    v.extend(tags);
    v
}
fn dma(body: &[u8]) -> Vec<u8> {
    let mut v = vec![0; 92];
    let n = body.len();
    v[84..86].copy_from_slice(&((n + 4) as u16).to_le_bytes());
    v.extend(body);
    v.extend([0; 4]);
    append_fcs(&mut v[92..], n).unwrap();
    v
}
#[test]
fn target_and_fcs() {
    for name in [&[0xffu8, 0, 23][..], &[42; 32], b"x"] {
        let body = build(name, &[3, 1, 6]);
        assert!(beacon::matches(&body, name));
        let mut d = dma(&body);
        assert!(target_beacon(&d, name));
        assert!(!target_beacon(&d, b"y"));
        assert!(!target_beacon(&d, &name[1..]));
        for n in 0..d.len() {
            assert!(!target_beacon(&d[..n], name))
        }
        for i in 92..d.len() {
            for bit in 0..8 {
                d[i] ^= 1 << bit;
                assert!(!target_beacon(&d, name));
                d[i] ^= 1 << bit;
            }
        }
        for i in [8, 33, 34, 84, 85, 88] {
            d[i] ^= 1;
            assert!(!target_beacon(&d, name));
            d[i] ^= 1;
        }
    }
}
#[test]
fn reject_ambiguous() {
    let mut ht = [0; 24];
    ht[..3].copy_from_slice(&[61, 22, 6]);
    assert!(beacon::matches(&build(b"a", &ht), b"a"));
    let mut both = ht.to_vec();
    both.extend([3, 1, 6]);
    assert!(beacon::matches(&build(b"a", &both), b"a"));
    both[2] = 5;
    assert!(!beacon::matches(&build(b"a", &both), b"a"));
    for tags in [
        &[][..],
        &[3, 1, 5],
        &[3, 1, 6, 3, 1, 6],
        &[3, 1, 6, 0, 1, 97],
        &[3, 1, 6, 61, 22, 6],
        &[3, 1, 6, 7],
    ] {
        assert!(!target_beacon(&dma(&build(b"a", tags)), b"a"));
    }
    for name in [&[][..], &[0; 3], &[1; 33]] {
        assert!(!target_beacon(&dma(&build(name, &[3, 1, 6])), name));
    }
    let mut v = build(b"a", &[3, 1, 6]);
    v[0] = 0x50;
    assert!(!target_beacon(&dma(&v), b"a"));
}
#[test]
fn same_descriptor() {
    let setup = "SETUP 1 0 0 0 0 1";
    let phy = "PHY 1 129 129 1 1";
    let l = [0, 16384, 1, 150, 0, 50, 0, 1, 1];
    assert_eq!(matched49("MATCH 0 1", 0, setup, l, phy), Some(1));
    for i in [2, 7, 8] {
        let mut x = l;
        x[i] = 2;
        assert!(matched49("MATCH 0 1", 0, setup, x, phy).is_none());
    }
    for s in ["MATCH 0 2", "MATCH 1 1", "MATCH 0 1 0", "MATCH 0 4"] {
        assert!(matched49(s, 0, setup, l, phy).is_none());
    }
}

#[test]
fn retired_slot() {
    use slos_rt::c6_wifi::{Kind, RX_CAPACITY, retired};
    let mut slot = [0; RX_CAPACITY];
    let bytes = dma(&build(b"unit", &[3, 1, 6]));
    let n = bytes.len();
    slot[..n].copy_from_slice(&bytes);
    let descriptor = |len: usize| (1u32 << 30) | ((len as u32) << 14) | RX_CAPACITY as u32;
    let ctrl = descriptor(n);
    let r = retired(ctrl, &slot, b"unit").unwrap();
    assert!(r.target && r.valid_fcs);
    assert_eq!(r.kind, Some(Kind::Beacon));
    assert_eq!(r.channel, Some(6));
    assert_eq!(r.frame_len, n as u32 - 92);
    assert_eq!(r.written, n as u32);
    assert!(!retired(ctrl, &slot, b"uni").unwrap().target);
    for bad in [
        ctrl ^ (1 << 31),
        ctrl ^ (1 << 30),
        ctrl ^ 1,
        descriptor(0),
        descriptor(RX_CAPACITY + 1),
    ] {
        assert!(retired(bad, &slot, b"unit").is_none());
    }
    for len in 1..n {
        let short = retired(descriptor(len), &slot, b"unit").unwrap();
        assert!(!short.valid_fcs && !short.target && short.kind.is_none());
    }
    slot[n - 1] ^= 1;
    let bad = retired(ctrl, &slot, b"unit").unwrap();
    assert_eq!(bad.frame_len, r.frame_len);
    assert!(!bad.valid_fcs && !bad.target && bad.kind.is_none());
    let mut data = [0; 32];
    data[0] = 8;
    let bytes = dma(&data);
    slot[..bytes.len()].copy_from_slice(&bytes);
    let good = retired(descriptor(bytes.len()), &slot, b"unit").unwrap();
    assert!(good.valid_fcs && !good.target);
    assert_eq!(good.kind, Some(Kind::Data));
}

#[test]
fn stopped_beacon() {
    use slos_rt::c6_queue::{REGION, completions};
    use slos_rt::c6_wifi::{RX_CAPACITY, layer45, retired};
    let mut slot = [0; RX_CAPACITY];
    let bytes = dma(&build(b"unit", &[3, 1, 6]));
    let n = bytes.len();
    let ctrl = (1 << 30) | ((n as u32) << 14) | RX_CAPACITY as u32;
    slot[..n].copy_from_slice(&bytes);
    for (bank, head) in [0x20100, 0x40100].into_iter().enumerate() {
        for (next, last, changes, mask) in [(head + 32, head, 17, 1), (0, head + 32, 51, 2)] {
            let count = completions(bank, 16384, next, last, REGION, changes).unwrap();
            let returned = (1 << count) - 1;
            for corrupt in [false, true] {
                slot[n - 1] = bytes[n - 1] ^ u8::from(corrupt);
                let packet = retired(ctrl, &slot, b"unit").unwrap();
                let mut lens = [0; 4];
                if count == 2 {
                    lens[0] = 8; // Previous unclassified short record
                }
                let idx = count as usize - 1;
                lens[idx] = packet.written;
                lens[idx + 2] = packet.frame_len;
                let [a, b, c, d] = lens;
                let passed = u32::from(packet.target) * mask;
                let fcs = u32::from(packet.valid_fcs) * mask;
                let class = u32::from(packet.kind.is_some()) * mask;
                let phy = format!(
                    "PHY 1 129 129 1 {class} 250 WIFI {bank} 16383999 16383999 3 1 5 {} {head} 2147483648 {head} 250000 16384 {next} {last} {REGION} 1 {changes} 0 0 1 rf=0",
                    head | 0x800000
                );
                let line = format!("LAYER 1 0 16384 {returned} {a} {b} {c} {d} {fcs} {class}");
                let layer = layer45(&line, 1, &phy, [0; 5]).unwrap();
                let setup = format!("SETUP 1 0 0 0 0 {passed}");
                let check = |m| matched49(&format!("MATCH 0 {m}"), 0, &setup, layer, &phy);
                assert_eq!(check(mask), (!corrupt).then_some(mask));
                assert!(check(3 ^ mask).is_none());
            }
        }
    }
}
