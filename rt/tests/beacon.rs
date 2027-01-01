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
