use slos_vectors::{TONES, run};
fn main() {
    let mut bank = [0; 16384];
    for tick in 1..=TONES {
        print!("VECTOR {tick}");
        for word in run(tick, &mut bank) {
            print!(" {word:08x}");
        }
        println!();
    }
}
