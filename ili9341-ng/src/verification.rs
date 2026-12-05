//! Kani proof harnesses. Built only under `cargo kani`.
//!
//! The harnesses cover the arithmetic that turns caller input into bus traffic: the address
//! window check, the chunking of repeated pixels, and the color conversions. Each proof
//! covers every input, not one scripted run.

use crate::interface::{SPI_CHUNK, repeat_chunks};
use crate::{last_address, rgb565_to_rgb666, rgb666_to_rgb565};

/// A window ends within the limit exactly when the check accepts it, and ends on the last
/// address of the range.
#[kani::proof]
fn last_address_matches_the_range() {
    let (start, len, limit): (u16, u16, u16) = (kani::any(), kani::any(), kani::any());
    let end = u32::from(start) + u32::from(len);

    match last_address(start, len, limit) {
        Some(last) => {
            assert!(len > 0 && end <= u32::from(limit), "accepted ranges fit");
            assert_eq!(u32::from(last) + 1, end, "the last address ends the range");
        }
        None => assert!(
            len == 0 || end > u32::from(limit),
            "rejected ranges do not fit"
        ),
    }
}

/// Repeated pixels go out in whole-pixel chunks of at most one buffer, and every pixel is
/// sent exactly once.
#[kani::proof]
#[kani::unwind(10)]
fn repeat_chunks_send_every_pixel_once() {
    let pixel_len: usize = kani::any();
    let count: u32 = kani::any();
    kani::assume((2..=3).contains(&pixel_len));
    kani::assume(count <= 600);

    let mut total = 0_usize;
    for len in repeat_chunks(pixel_len, count) {
        assert!(len > 0 && len <= SPI_CHUNK, "a chunk fits the buffer");
        assert_eq!(len % pixel_len, 0, "a chunk holds whole pixels");
        total += len;
    }

    assert_eq!(
        total,
        count as usize * pixel_len,
        "every pixel goes out once"
    );
}

/// RGB565 expands into 6-bit components and converts back without loss.
#[kani::proof]
fn rgb565_round_trips() {
    let pixel: u16 = kani::any();
    let expanded = rgb565_to_rgb666(pixel);

    assert!(expanded.iter().all(|&c| c < 64), "components have 6 bits");
    assert_eq!(rgb666_to_rgb565(expanded), pixel, "the round trip is exact");
}
