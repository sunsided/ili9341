//! Kani proof harnesses. Built only under `cargo kani`.
//!
//! The harnesses prove the parameter encodings for every value: the bytes a driver sends
//! decode back into the value it meant.

use hardware_commands::{FromBits, ToBits};

use crate::{ColumnAddressSet, MemoryAccessControl, PixelFormat, VerticalScrollingDefinition};

/// An address window encodes as start and end, both big-endian.
#[kani::proof]
fn address_window_is_big_endian() {
    let window = ColumnAddressSet {
        start: kani::any(),
        end: kani::any(),
    };
    let [sh, sl, eh, el] = window.to_bits();

    assert_eq!(
        u16::from_be_bytes([sh, sl]),
        window.start,
        "start goes first"
    );
    assert_eq!(u16::from_be_bytes([eh, el]), window.end, "end follows");
}

/// The scroll definition encodes its three line counts in order.
#[kani::proof]
fn scroll_definition_is_big_endian() {
    let area = VerticalScrollingDefinition {
        top_fixed: kani::any(),
        scrolling: kani::any(),
        bottom_fixed: kani::any(),
    };
    let [t0, t1, s0, s1, b0, b1] = area.to_bits();

    assert_eq!(u16::from_be_bytes([t0, t1]), area.top_fixed, "top first");
    assert_eq!(
        u16::from_be_bytes([s0, s1]),
        area.scrolling,
        "scrolling second"
    );
    assert_eq!(
        u16::from_be_bytes([b0, b1]),
        area.bottom_fixed,
        "bottom last"
    );
}

/// The one-byte parameters decode back into the value that encoded them.
#[kani::proof]
fn byte_parameters_round_trip() {
    let byte: u8 = kani::any();
    let madctl = MemoryAccessControl::from_bits(byte);
    let colmod = PixelFormat::from_bits(byte);

    assert_eq!(
        <MemoryAccessControl as FromBits<[u8; 1]>>::from_bits(madctl.to_bits()),
        madctl,
        "MADCTL round trip"
    );
    assert_eq!(
        <PixelFormat as FromBits<[u8; 1]>>::from_bits(colmod.to_bits()),
        colmod,
        "COLMOD round trip"
    );
}
