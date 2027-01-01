use slos_rt::{
    c6_wifi::{rx_fcs, verify},
    wifi::append_fcs,
};

const LOGS: [&str; 2] = [
    include_str!("../../verification/v33/c6-wifi.txt"),
    include_str!("../../verification/v33/c6-repeat.txt"),
];
fn rows(log: &str) -> [&str; 2] {
    let mut lines = log.lines().skip(1);
    [lines.next().unwrap(), lines.next().unwrap()]
}
#[test]
fn hardware() {
    for log in LOGS {
        let pair = rows(log);
        let audit = verify(pair).unwrap();
        assert_eq!(audit.to_string(), log.lines().nth(3).unwrap());
        assert_eq!((audit.completions, audit.data_fcs), (0, 0));
        assert_eq!(verify([pair[1], pair[0]]), None);
        for i in 0..2 {
            for j in 0..22 {
                let mut fields = pair[i].split_ascii_whitespace().collect::<Vec<_>>();
                fields[j] = "4294967295";
                let line = fields.join(" ");
                let mut invalid = pair;
                invalid[i] = &line;
                assert_eq!(verify(invalid), None);
            }
        }
    }
}
#[test]
fn synthetic_returns() {
    let one = "WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082261760 1 17 1 0 1 rf=0";
    let two = "WIFI 1 16383999 16383999 3 1 6 8651008 262400 2147483648 262400 250100 16384 0 262432 1082392864 1 51 3 0 1 rf=0";
    let a = verify([one, two]).unwrap();
    assert_eq!((a.completions, a.data_fcs), (3, 3));
    for bad in [
        one.replace("16384 ", "0 "),
        one.replace("17 1 ", "17 2 "),
        one.replace("17 1 ", "81 1 "),
        one.replace("17 1 ", "1 1 "),
        one.replace("131360", "0"),
    ] {
        assert!(verify([&bad, two]).is_none());
    }
    let idle = rows(LOGS[0])[0].replace(" 0 131328 0 ", " 16384 131328 0 ");
    assert!(verify([&idle, two]).is_none());
}
#[test]
fn envelope() {
    for extra in [0usize, 4, 300] {
        let mut bytes = [0u8; 1700];
        bytes[33..35].copy_from_slice(&(extra as u16).to_le_bytes());
        let base = 84 + extra;
        let frame = base + 8;
        bytes[base] = 36;
        bytes[frame] = 8;
        append_fcs(&mut bytes[frame..], 32).unwrap();
        let end = frame + 36;
        assert!(rx_fcs(&bytes[..end]));
        assert_eq!(
            slos_rt::c6_wifi::length_and_fcs(&bytes[..end]),
            Some((36, true))
        );
        bytes[end - 1] ^= 1;
        assert_eq!(
            slos_rt::c6_wifi::length_and_fcs(&bytes[..end]),
            Some((36, false))
        );
        assert_eq!(slos_rt::c6_wifi::length_and_fcs(&bytes[..end - 1]), None);
        bytes[end - 1] ^= 1;
        for n in 0..end {
            assert!(!rx_fcs(&bytes[..n]));
        }
        for i in [8, 33, 34, base, base + 1, base + 4, frame + 14, end - 1] {
            bytes[i] ^= 1;
            assert!(!rx_fcs(&bytes));
            bytes[i] ^= 1;
        }
        bytes[frame] = 0x80;
        append_fcs(&mut bytes[frame..], 32).unwrap();
        assert!(!rx_fcs(&bytes));
    }
}

#[test]
fn distinct_evidence() {
    use slos_rt::c6_wifi::layer45;
    let phy = "PHY 1 129 129 1 0 250 WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082261760 1 17 1 0 1 rf=0";
    let ends = [7500, 40, 48, 49, 1];
    let row = "LAYER 1 2 16384 1 128 0 36 0 1 1";
    assert!(layer45(row, 1, phy, ends).is_some());
    for (a, b) in [
        (" 2 ", " 0 "),
        ("16384", "0"),
        ("128", "127"),
        ("36", "0"),
        ("0 1 1", "0 0 1"),
        (" 1 128", " 3 128"),
    ] {
        assert!(layer45(&row.replace(a, b), 1, phy, ends).is_none());
    }
}

#[test]
fn split_last_pointer() {
    // RX_LAST supplies the offset even if the region register holds only a prefix.
    let one = "WIFI 0 16383999 16383999 3 1 5 8519936 131328 2147483648 131328 250000 16384 131360 131328 1082130432 1 17 1 0 1 rf=0";
    let two = "WIFI 1 16383999 16383999 3 1 6 8651008 262400 2147483648 262400 250100 16384 0 262432 1082130432 1 51 3 0 1 rf=0";
    let audit = verify([one, two]).unwrap();
    assert_eq!((audit.completions, audit.data_fcs), (3, 3));
    for broken in [
        one.replace(" 1082130432 ", " 1083179008 "),
        one.replace(" 131360 131328 ", " 131360 262400 "),
        one.replace(" 131360 131328 ", " 131360 131360 "),
        one.replace(" 131360 131328 ", " 131360 0 "),
        one.replace(" 16384 ", " 0 "),
        one.replace(" 16384 ", " 16512 "),
        one.replace(" 17 1 ", " 1 1 "),
    ] {
        assert!(verify([&broken, two]).is_none());
    }
}
