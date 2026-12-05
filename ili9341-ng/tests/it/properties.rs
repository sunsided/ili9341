//! Property tests: the parameter encodings of the typed commands, the color conversions,
//! and pixel writes and reads against the behavioral model for any area and orientation.

use core::cell::RefCell;
use fake_bus::FakeDelay;
use ili9341_ng::commands::hardware_commands::{Command as _, Query, ToBits};
use ili9341_ng::commands::{
    ColumnAddressSet, GetScanline, MemoryAccessControl, PageAddressSet, PartialArea,
    ReadDisplayStatus, ReadMemoryAccessControl, Scanline, VerticalScrollingDefinition,
};
use ili9341_ng::{
    Error, Ili9341, Opcode, Orientation, SpiInterface, rgb565_to_rgb666, rgb666_to_rgb565,
};
use ili9341_sim::{FakeSpi, Ili9341Model, InterfaceMode, Line, SimPin};
use proptest::prelude::*;

/// Returns any orientation.
fn orientation() -> impl Strategy<Value = Orientation> {
    prop_oneof![
        Just(Orientation::Portrait),
        Just(Orientation::Landscape),
        Just(Orientation::PortraitFlipped),
        Just(Orientation::LandscapeFlipped),
    ]
}

/// Returns an initialized driver on SPI against `model`.
fn display(model: &RefCell<Ili9341Model>) -> Ili9341<SpiInterface<FakeSpi<'_>, SimPin<'_>>> {
    let interface = SpiInterface::new(FakeSpi::new(model), SimPin::new(model, Line::Dc));
    let mut display = Ili9341::new(interface);
    display.init(&mut FakeDelay::new(model)).unwrap();
    display
}

proptest! {
    /// Address windows go out as start and end, both big-endian, behind their opcode.
    #[test]
    fn address_ranges_are_big_endian(start: u16, end: u16) {
        let [sh, sl] = start.to_be_bytes();
        let [eh, el] = end.to_be_bytes();
        let expected = [sh, sl, eh, el];

        prop_assert_eq!(ColumnAddressSet { start, end }.to_bits(), expected);
        prop_assert_eq!(PageAddressSet { start, end }.to_bits(), expected);
        prop_assert_eq!(PartialArea { start, end }.to_bits(), expected);
        prop_assert_eq!(ColumnAddressSet::OPCODE, Opcode::CASET.code());
        prop_assert_eq!(PageAddressSet::OPCODE, Opcode::PASET.code());
        prop_assert_eq!(PartialArea::OPCODE, Opcode::PTLAR.code());
    }

    /// The scroll definition goes out as three big-endian line counts, in order.
    #[test]
    fn scroll_definition_is_three_big_endian_words(
        top_fixed: u16,
        scrolling: u16,
        bottom_fixed: u16,
    ) {
        let bytes = VerticalScrollingDefinition { top_fixed, scrolling, bottom_fixed }.to_bits();

        prop_assert_eq!(u16::from_be_bytes([bytes[0], bytes[1]]), top_fixed);
        prop_assert_eq!(u16::from_be_bytes([bytes[2], bytes[3]]), scrolling);
        prop_assert_eq!(u16::from_be_bytes([bytes[4], bytes[5]]), bottom_fixed);
    }

    /// `MADCTL` encodes and decodes through its query without loss.
    #[test]
    fn memory_access_control_round_trips(bits: u8) {
        let madctl = MemoryAccessControl::from_bits(bits);

        prop_assert_eq!(madctl.to_bits(), [bits]);
        prop_assert_eq!(ReadMemoryAccessControl::decode(&[bits]), Ok(madctl));
    }

    /// Multi-byte responses decode big-endian; the scanline keeps its 10 bits.
    #[test]
    fn responses_decode_big_endian(status: [u8; 4], line: [u8; 2]) {
        prop_assert_eq!(ReadDisplayStatus::decode(&status).map(|s| s.0), Ok(u32::from_be_bytes(status)));
        prop_assert_eq!(GetScanline::decode(&line), Ok(Scanline(u16::from_be_bytes(line) & 0x3FF)));
    }

    /// RGB565 survives the expansion to RGB666 and back.
    #[test]
    fn rgb565_round_trips(pixel: u16) {
        let expanded = rgb565_to_rgb666(pixel);

        prop_assert!(expanded.iter().all(|&c| c < 64));
        prop_assert_eq!(rgb666_to_rgb565(expanded), pixel);
    }

    /// The model receives exactly the parameters of a typed command.
    #[test]
    fn send_delivers_the_encoding(start: u16, end: u16) {
        let model = RefCell::new(Ili9341Model::new(InterfaceMode::Spi));
        let mut display = display(&model);
        display.send(ColumnAddressSet { start, end }).unwrap();

        let sent = model.borrow().parameters(Opcode::CASET.code()).to_vec();
        prop_assert_eq!(sent, ColumnAddressSet { start, end }.to_bits());
    }

    /// Any area either lies on the screen and reads back what was drawn, or is rejected
    /// without a change to the frame memory.
    #[test]
    fn pixels_read_back_or_out_of_bounds(
        orientation in orientation(),
        x in 0_u16..330,
        y in 0_u16..330,
        width in 0_u16..12,
        height in 0_u16..12,
        seed: u16,
    ) {
        let model = RefCell::new(Ili9341Model::new(InterfaceMode::Spi));
        let mut display = display(&model);
        display.set_orientation(orientation).unwrap();
        let (screen_width, screen_height) = display.dimensions();
        let count = usize::from(width).checked_mul(usize::from(height)).unwrap();
        let pixels: Vec<u16> = (0..count)
            .map(|n| seed.wrapping_add(u16::try_from(n).unwrap().wrapping_mul(0x9E37)))
            .collect();
        let changes = model.borrow().changes();

        let result = display.draw_pixels(x, y, width, height, pixels.iter().copied());

        let fits = |start: u16, len: u16, screen: u16| {
            start.checked_add(len).is_some_and(|end| end <= screen)
        };
        let on_screen = fits(x, width, screen_width) && fits(y, height, screen_height);
        if count > 0 && !on_screen {
            prop_assert_eq!(result, Err(Error::OutOfBounds));
            prop_assert_eq!(model.borrow().changes(), changes);
        } else {
            prop_assert_eq!(result, Ok(()));
            let mut read = vec![[0_u8; 3]; count];
            display.read_pixels_rgb666(x, y, width, height, &mut read).unwrap();
            prop_assert_eq!(read.into_iter().map(rgb666_to_rgb565).collect::<Vec<_>>(), pixels);
        }
    }
}
