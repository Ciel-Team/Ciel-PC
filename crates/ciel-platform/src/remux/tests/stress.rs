//! Damaged videos are refused, never a panic or a hang.

use super::super::unfragment;
use super::fragmented;

#[test]
fn a_damaged_video_is_refused_not_a_panic() {
    let good = fragmented();
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |most: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most.max(1) as u64) as usize
    };
    for round in 0..20_000 {
        let mut file = good.clone();
        for _ in 0..1 + next(4) {
            let at = next(file.len());
            match next(6) {
                // A box size of 1, then a 64-bit size that runs off the end of memory.
                4 => {
                    file.splice(at..(at + 4).min(file.len()), [0, 0, 0, 1])
                        .for_each(drop);
                    let wide = (at + 8).min(file.len());
                    file.splice(wide..(wide + 8).min(file.len()), [0xff; 8])
                        .for_each(drop);
                }
                5 => {
                    let size = (next(64) as u32).to_be_bytes();
                    file.splice(at..(at + 4).min(file.len()), size)
                        .for_each(drop);
                }
                0 => file[at] = 0xff,
                1 => file[at] = 0,
                2 => file[at] ^= 1 << next(8),
                _ => file.truncate(at),
            }
            if file.is_empty() {
                break;
            }
        }
        let survived = std::panic::catch_unwind(|| drop(unfragment(&file)));
        assert!(survived.is_ok(), "round {round} panicked on {file:?}");
    }
}
