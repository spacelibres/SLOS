use slos_rt::c6_wifi::{Kind, RX_ACTIVE, classify, verify_front};
use slos_rt::wifi::append_fcs;

fn frame(tags: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; 92 + 36 + tags.len() + 4];
    let len = (bytes.len() - 92) as u16;
    bytes[84..86].copy_from_slice(&len.to_le_bytes());
    let b = &mut bytes[92..];
    b[0] = 0x80;
    b[4..10].fill(255);
    b[10] = 2;
    b[16] = 2;
    b[32] = 100;
    b[34] = 1;
    b[36..36 + tags.len()].copy_from_slice(tags);
    append_fcs(b, 36 + tags.len()).unwrap();
    bytes
}
#[test]
fn beacon() {
    let bytes = frame(&[0, 0, 1, 1, 2]);
    assert_eq!(classify(&bytes), Some(Kind::Beacon));
    for n in 0..bytes.len() {
        assert_eq!(classify(&bytes[..n]), None);
    }
    for i in 92..bytes.len() {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert_eq!(classify(&bad), None);
    }
    for i in [1, 4, 10, 16, 22, 34] {
        let mut bad = bytes.clone();
        bad[92 + i] ^= 1;
        let n = bad.len() - 96;
        append_fcs(&mut bad[92..], n).unwrap();
        assert_eq!(classify(&bad), None);
    }
    for tags in [
        &[][..],
        &[0],
        &[0, 0],
        &[1, 1, 2],
        &[0, 0, 1, 0],
        &[0, 0, 1, 1, 2, 0, 0],
        &[0, 0, 1, 1, 2, 3, 255],
    ] {
        assert_eq!(classify(&frame(tags)), None);
    }
    for n in 0..=255u8 {
        let mut tags = vec![0, n];
        tags.resize(n as usize + 2, 0);
        tags.extend([1, 1, 2]);
        assert_eq!(classify(&frame(&tags)).is_some(), n <= 32);
    }
}

fn synthetic() -> [String; 4] {
    core::array::from_fn(|i| {
        let bank = i % 2;
        let base = 0x20100 + bank * 0x20000;
        let on = usize::from(i == 1 || i == 2);
        let s = on * 103153853;
        format!(
            "PHY {on} {s} {s} 1 0 250 WIFI {bank} 16383999 16383999 3 1 5 {} {base} 2147483648 {base} 250000 0 {base} 0 1082130432 1 0 0 0 1 rf=0",
            0x800000 | base
        )
    })
}
#[test]
fn control() {
    assert_eq!(RX_ACTIVE, 103153853);
    let records = synthetic();
    let rows = records.each_ref().map(String::as_str);
    let audit = verify_front(rows).unwrap();
    assert_eq!(audit.listen_us, [500000; 2]);
    for i in 0..4 {
        for j in 0..7 {
            let mut fields: Vec<_> = rows[i].split_ascii_whitespace().collect();
            fields[j] = "999";
            let invalid = fields.join(" ");
            let mut corrupted = rows;
            corrupted[i] = &invalid;
            assert_eq!(verify_front(corrupted), None);
        }
        let mut wrong = rows;
        wrong.swap(i, (i + 1) % 4);
        assert_eq!(verify_front(wrong), None);
    }
}
#[test]
fn returns() {
    let mut r = synthetic();
    r[2]="PHY 1 103153853 103153853 1 1 250 WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082261760 1 17 0 0 1 rf=0".into();
    let a = verify_front(r.each_ref().map(String::as_str)).unwrap();
    assert_eq!(a.beacons, [0, 1]);
    assert_eq!(a.returned, [0, 1]);
    assert_eq!(a.data, [0, 0]);
    r[2] = r[2].replace("17 0 0", "17 1 0");
    assert_eq!(verify_front(r.each_ref().map(String::as_str)), None);
    r[2] = r[2].replace("1 1 250", "1 2 250");
    assert_eq!(verify_front(r.each_ref().map(String::as_str)), None);
}

#[test]
fn channel_evidence() {
    use slos_rt::c6_wifi::beacon_channel;
    let base = [0, 0, 1, 1, 2];
    for c in 0..=255u8 {
        let expected = (1..=14).contains(&c).then_some(c);
        let mut tags = base.to_vec();
        tags.extend([3, 1, c]);
        let mut ht = vec![61, 22, c];
        ht.resize(24, 0);
        assert_eq!(beacon_channel(&frame(&tags)), expected);
        assert_eq!(
            beacon_channel(&frame(&[base.as_slice(), &ht].concat())),
            expected
        );
        tags.extend(&ht);
        let mut bytes = frame(&tags);
        assert_eq!(beacon_channel(&bytes), expected);
        bytes[92 + 36] ^= 1;
        assert_eq!(beacon_channel(&bytes), None);
        tags[10] = c.wrapping_add(1);
        assert_eq!(beacon_channel(&frame(&tags)), None);
        tags[10] = c;
        tags.extend_from_slice(&ht);
        assert_eq!(beacon_channel(&frame(&tags)), None);
    }
    for bad in [
        &[][..],
        &[3, 0],
        &[3, 2, 6, 6],
        &[3, 1, 6, 3, 1, 6],
        &[61, 1, 6],
        &[61, 22, 6],
    ] {
        assert_eq!(
            beacon_channel(&frame(&[base.as_slice(), bad].concat())),
            None
        );
    }
}
