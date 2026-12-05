//! Fuzzes the driver with arbitrary sequences of calls against the behavioral model.
//!
//! Each input byte pair selects an operation and its arguments: areas, lines, colors and
//! settings that may lie anywhere, on or off the screen. The driver must never panic, must
//! reject out-of-range arguments with an error, must never send a command that the model
//! ignores, and every pixel it reads back must be the one it drew last.

#![no_main]

use core::cell::RefCell;
use fake_bus::FakeDelay;
use ili9341_ng::{
    ColorDepth, Error, Ili9341, Orientation, SpiInterface, TearingEffect, rgb666_to_rgb565,
};
use ili9341_sim::{FakeSpi, Ili9341Model, InterfaceMode, Line, SimPin};
use libfuzzer_sys::fuzz_target;

/// The driver under test, on SPI against the model.
type Display<'a> = Ili9341<SpiInterface<FakeSpi<'a>, SimPin<'a>>>;

/// Reads the next argument byte, or 0 at the end of the input.
fn next(bytes: &mut impl Iterator<Item = u8>) -> u8 {
    bytes.next().unwrap_or(0)
}

/// Reads the next 16-bit argument, scaled so that values around the screen size are common.
fn coordinate(bytes: &mut impl Iterator<Item = u8>) -> u16 {
    u16::from(next(bytes)) * 3 / 2
}

/// Checks that a call either succeeds or reports an argument out of range.
fn check(result: Result<(), Error<impl core::fmt::Debug>>) {
    match result {
        Ok(()) | Err(Error::OutOfBounds | Error::BufferLength) => {}
        Err(Error::Interface(error)) => panic!("the model never fails: {error:?}"),
    }
}

/// Draws a small area and reads it back when it lies on the screen.
fn draw_and_read(display: &mut Display<'_>, bytes: &mut impl Iterator<Item = u8>) {
    let (x, y) = (coordinate(bytes), coordinate(bytes));
    let (width, height) = (u16::from(next(bytes) % 8), u16::from(next(bytes) % 8));
    let color = u16::from_be_bytes([next(bytes), next(bytes)]);
    let count = usize::from(width) * usize::from(height);

    let drawn = display.fill_rect(x, y, width, height, color);
    check(drawn);
    if drawn.is_err() {
        return;
    }

    let mut pixels = vec![[0; 3]; count];
    display
        .read_pixels_rgb666(x, y, width, height, &mut pixels)
        .unwrap();
    // Both color depths store the RGB565 color expanded to RGB666, which converts back
    // without loss.
    assert!(pixels.iter().all(|&p| rgb666_to_rgb565(p) == color));
}

/// Runs one operation selected by `op`.
fn step(display: &mut Display<'_>, op: u8, bytes: &mut impl Iterator<Item = u8>) {
    match op % 10 {
        0 => draw_and_read(display, bytes),
        1 => {
            let orientation = match next(bytes) % 4 {
                0 => Orientation::Portrait,
                1 => Orientation::Landscape,
                2 => Orientation::PortraitFlipped,
                _ => Orientation::LandscapeFlipped,
            };
            check(display.set_orientation(orientation));
        }
        2 => {
            let depth = if next(bytes) % 2 == 0 {
                ColorDepth::Bits16
            } else {
                ColorDepth::Bits18
            };
            check(display.set_color_depth(depth));
        }
        3 => check(display.set_scroll_area(coordinate(bytes), coordinate(bytes))),
        4 => check(display.set_scroll_start(coordinate(bytes))),
        5 => check(display.set_partial_area(coordinate(bytes), coordinate(bytes))),
        6 => check(display.set_frame_rate(next(bytes) % 6, next(bytes) % 40)),
        7 => {
            let mode = match next(bytes) % 3 {
                0 => None,
                1 => Some(TearingEffect::VBlank),
                _ => Some(TearingEffect::VAndHBlank),
            };
            check(display.set_tearing_effect(mode));
        }
        8 => check(display.set_tear_scanline(coordinate(bytes))),
        _ => {
            display.read_display_status().unwrap();
            display.read_power_mode().unwrap();
            display.read_scanline().unwrap();
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let model = RefCell::new(Ili9341Model::new(InterfaceMode::Spi));
    let interface = SpiInterface::new(FakeSpi::new(&model), SimPin::new(&model, Line::Dc));
    let mut display = Ili9341::new(interface);
    display.init(&mut FakeDelay::new(&model)).unwrap();

    let mut bytes = data.iter().copied();
    while let Some(op) = bytes.next() {
        step(&mut display, op, &mut bytes);
    }

    assert_eq!(model.borrow().ignored_commands(), 0);
});
