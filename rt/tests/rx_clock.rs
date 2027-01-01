use slos_rt::c6_clock::{active, verify};

#[test]
fn match_passive_clock_reference_without_changing_apb() {
    let (reference, _) =
        slos_rt::c6_queue::reference58(include_str!("../../verification/v58/reference.txt"))
            .unwrap();
    assert!(reference.target[0] > 0);
    assert_eq!(active("free6", 1), Some([131071, 97791]));
    assert_eq!(active("free6", 2), active("fe6", 1));
    for sample in &reference.checks[2..4] {
        assert_eq!(active("fe6", 2), Some([sample[1], sample[2]]));
    }
    for mode in ["free6", "fe6", "analog6"] {
        for i in 0..4 {
            let [enable, force] = active(mode, i).unwrap();
            assert_eq!(enable & 0x10600, 0x10600);
            assert_eq!(enable & 0x1ff, 0x1ff);
            assert_eq!(force & !enable, 0);
        }
    }
    assert_eq!(active("live6", 2), None);
    assert_eq!(active("fe6", 4), None);
}

#[test]
fn reject_any_bit_flip_including_high_bits_and_restore() {
    for mode in ["free6", "fe6", "analog6"] {
        for i in 0..4 {
            let [enable, force] = active(mode, i).unwrap().map(|v| v | 0xf80000);
            let full = 0xf9ffff;
            let start = if i == 1 || i == 2 { 0xf97dff } else { full };
            let mut words = [
                full, start, full, force, enable, force, enable, force, full, force, full, start,
                250,
            ];
            let render = |values: [u32; 13]| {
                format!("RXCLK {i} {}", values.map(|x| x.to_string()).join(" "))
            };
            let valid = render(words);
            assert_eq!(verify(&valid, mode, i), Some(words));
            assert_eq!(verify(&valid, mode, (i + 1) % 4), None);
            assert_eq!(verify(&format!("{valid} 0"), mode, i), None);
            for k in 0..words.len() {
                for bit in 0..32 {
                    words[k] ^= 1 << bit;
                    assert_eq!(verify(&render(words), mode, i), None);
                    words[k] ^= 1 << bit;
                }
            }
        }
    }
}
