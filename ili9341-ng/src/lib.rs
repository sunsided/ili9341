//! # Ilitek ILI9341 TFT LCD controller driver
//!
//! > A platform-agnostic driver for the Ilitek ILI9341 240×320 TFT LCD controller.
//!
//! This driver was built using [`embedded-hal`] 1.0 and [`ili9341-commands`]. Enable the
//! `async` feature for an equivalent driver on [`embedded-hal-async`] in the `asynch`
//! module, and the `embedded-graphics` feature for a [`DrawTarget`] implementation on the
//! blocking driver: `Rgb565` on the driver, `Rgb666` through `Ili9341::rgb666`.
//!
//! ## Interfaces
//!
//! The driver talks to the controller through an [`Interface`]:
//!
//! - [`SpiInterface`]: 4-wire SPI ([`SpiDevice`] plus the `D/CX` pin).
//! - [`ParallelInterface`]: the 8080-I 8-bit or 16-bit parallel bus, driven through an
//!   [`OutputBus`]. [`GpioBus`] implements it on individual pins; implement [`OutputBus`]
//!   yourself for a faster port write.
//!
//! Reading ([`ReadInterface`]) works over SPI with `SDO` connected, which many modules
//! leave open, and over the parallel bus with `RDX` connected and a [`ReadBus`] that
//! switches the data lines to inputs.
//!
//! ## Pixels
//!
//! The controller runs in 16-bit (RGB565) or 18-bit (RGB666) color, see [`ColorDepth`].
//! Either way, the driver takes RGB565 pixels as `u16` and RGB666 pixels as `[r, g, b]`
//! with 6-bit components, and converts them to the configured depth.
//!
//! ## Bulk transfers
//!
//! [`Ili9341::draw_raw`] writes pixel data from a byte slice in the controller's format,
//! and [`SpiInterface`] passes it to the SPI device in one write: with a DMA-capable
//! device, a framebuffer can go out without a copy. Fills send one pixel repeatedly from a
//! prepared buffer.
//!
//! ## Tearing
//!
//! The controller refreshes the panel at about 70 Hz from the frame memory. To update
//! without tearing, enable its `TE` output with [`Ili9341::set_tearing_effect`], wait for
//! the pulse on a GPIO with [`wait_for_tear`], then write. Without a `TE` line,
//! [`Ili9341::read_scanline`] tells where the refresh is.
//!
//! ## Typed commands
//!
//! [`Ili9341::send`] sends any command of [`commands`] that carries parameters, and
//! [`Ili9341::query`] sends any read command and decodes its response. Both work through
//! the traits of [`hardware_commands`](commands::hardware_commands), so your own command
//! types work the same way:
//!
//! ```
//! use ili9341_ng::commands::{FrameRateControl, ReadPowerMode};
//! use ili9341_ng::{Error, Ili9341, ReadInterface};
//!
//! fn slow_down<DI: ReadInterface>(display: &mut Ili9341<DI>) -> Result<bool, Error<DI::Error>> {
//!     // 61 Hz: 31 clocks per line, no division.
//!     display.send(FrameRateControl { division: 0, clocks_per_line: 31 })?;
//!     Ok(display.query(ReadPowerMode)?.display_on())
//! }
//! ```
//!
//! ## Scrolling and partial mode
//!
//! Both work on frame memory lines: the 320 lines along the long side of the panel,
//! independent of the [`Orientation`]. In landscape, they scroll or limit columns.
//!
//! [`embedded-hal`]: https://crates.io/crates/embedded-hal
//! [`embedded-hal-async`]: https://crates.io/crates/embedded-hal-async
//! [`ili9341-commands`]: https://crates.io/crates/ili9341-commands
//! [`SpiDevice`]: embedded_hal::spi::SpiDevice
//! [`DrawTarget`]: https://docs.rs/embedded-graphics-core/latest/embedded_graphics_core/draw_target/trait.DrawTarget.html

#![deny(missing_docs)]
#![no_std]
#![forbid(unsafe_code)]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

#[macro_use]
mod driver;
#[macro_use]
mod interface;

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub mod asynch;
#[cfg(feature = "embedded-graphics")]
mod graphics;
#[cfg(kani)]
mod verification;

/// Doctests for the code examples in README.md (not part of the API).
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

#[cfg(feature = "embedded-graphics")]
pub use graphics::Rgb666Target;
pub use ili9341_commands as commands;
pub use ili9341_commands::{HEIGHT, Opcode, WIDTH};
pub use interface::{
    GpioBus, InterfaceError, OutputBus, ParallelInterface, ReadBus, SpiInterface, Word,
};

/// How long `RESX` is held low during [`reset`], in microseconds.
///
/// The datasheet requires at least 10 µs; shorter pulses may not reset the chip.
pub const RESET_PULSE_US: u32 = 20;

/// How long to wait after a hardware or software reset before sending commands, in
/// milliseconds.
///
/// The datasheet requires 5 ms, or 120 ms if the controller was in sleep-out mode.
pub const RESET_DELAY_MS: u32 = 120;

/// How long to wait after `SLPOUT` before sending `SLPIN` or showing content, in
/// milliseconds.
pub const SLEEP_OUT_DELAY_MS: u32 = 120;

/// How long to wait after `SLPIN`, in milliseconds.
///
/// The datasheet requires 5 ms before the next command, and 120 ms before `SLPOUT`.
/// Waiting the full 120 ms lets a wake follow at any time.
pub const SLEEP_IN_DELAY_MS: u32 = 120;

/// Power, VCOM, frame rate and gamma settings sent by [`Ili9341::init`] after the
/// software reset, as `(command, parameters)`.
///
/// For a panel that needs other values, pass your own sequence to
/// [`Ili9341::init_with`].
///
/// The values come from the `begin()` sequence of [Adafruit_ILI9341], present since its
/// oldest file history ([`a82528f`], 2014-01-02) without a note on their origin.
/// [TFT_eSPI] copied them; its maintainer wrote: "The init sequence was pulled from the
/// Adafruit ILI9341 library a few years ago. [...] You may find you can delete those lines
/// and it will not make a difference!" ([Arduino forum, 2018][forum]).
///
/// [Adafruit_ILI9341]: https://github.com/adafruit/Adafruit_ILI9341
/// [`a82528f`]: https://github.com/adafruit/Adafruit_ILI9341/blob/a82528fb6a5c6ba39b3bc411123df68ab5cdce0d/Adafruit_ILI9341.cpp
/// [TFT_eSPI]: https://github.com/Bodmer/TFT_eSPI/blob/master/TFT_Drivers/ILI9341_Init.h
/// [forum]: https://forum.arduino.cc/t/bodmer-ili9341-master-library-vs-datasheet/518777
pub const PANEL_INIT: &[(u8, &[u8])] = &[
    // Undocumented: not in the datasheet, effect unknown. An Adafruit forum thread
    // reportedly attributes it to Ilitek and the panel maker (unverified, page not
    // readable): https://forums.adafruit.com/viewtopic.php?f=47&t=63229
    (0xEF, &[0x03, 0x80, 0x02]),
    (Opcode::PWCTRLB.code(), &[0x00, 0xC1, 0x30]),
    (Opcode::PWRONSEQ.code(), &[0x64, 0x03, 0x12, 0x81]),
    (Opcode::DTCTRLA.code(), &[0x85, 0x00, 0x78]),
    (Opcode::PWCTRLA.code(), &[0x39, 0x2C, 0x00, 0x34, 0x02]),
    (Opcode::PUMPRATIO.code(), &[0x20]),
    (Opcode::DTCTRLB.code(), &[0x00, 0x00]),
    // GVDD = 4.60 V.
    (Opcode::PWCTRL1.code(), &[0x23]),
    (Opcode::PWCTRL2.code(), &[0x10]),
    // VCOMH = 4.250 V, VCOML = -1.500 V.
    (Opcode::VMCTRL1.code(), &[0x3E, 0x28]),
    (Opcode::VMCTRL2.code(), &[0x86]),
    // 79 Hz frame rate.
    (Opcode::FRMCTR1.code(), &[0x00, 0x18]),
    (Opcode::DISCTRL.code(), &[0x08, 0x82, 0x27]),
    // 3-gamma off, gamma curve 1.
    (Opcode::ENABLE_3G.code(), &[0x00]),
    (Opcode::GAMSET.code(), &[0x01]),
    (
        Opcode::PGAMCTRL.code(),
        &[
            0x0F, 0x31, 0x2B, 0x0C, 0x0E, 0x08, 0x4E, 0xF1, 0x37, 0x07, 0x10, 0x03, 0x0E, 0x09,
            0x00,
        ],
    ),
    (
        Opcode::NGAMCTRL.code(),
        &[
            0x00, 0x0E, 0x14, 0x03, 0x11, 0x07, 0x31, 0xC1, 0x48, 0x08, 0x0F, 0x0C, 0x31, 0x36,
            0x0F,
        ],
    ),
];

/// The color depth of the controller's pixel interface (`COLMOD`).
///
/// The frame memory always holds 18 bits per pixel; in 16-bit mode, the controller
/// expands red and blue from 5 to 6 bits.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ColorDepth {
    /// RGB565: two bytes per pixel.
    #[default]
    Bits16,
    /// RGB666: three bytes per pixel.
    Bits18,
}

impl ColorDepth {
    /// The bytes per pixel of the pixel data: 2 or 3.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Bits16 => 2,
            Self::Bits18 => 3,
        }
    }

    /// The `COLMOD` parameter.
    #[must_use]
    pub const fn pixel_format(self) -> commands::PixelFormat {
        let bpp = match self {
            Self::Bits16 => commands::PixelFormat::BPP_16,
            Self::Bits18 => commands::PixelFormat::BPP_18,
        };
        commands::PixelFormat::new().with_dpi(bpp).with_dbi(bpp)
    }
}

/// Converts an RGB565 pixel into 6-bit `[r, g, b]` components, copying the most
/// significant bit of red and blue into their new least significant bit.
#[must_use]
pub const fn rgb565_to_rgb666(pixel: u16) -> [u8; 3] {
    let [high, low] = pixel.to_be_bytes();
    let r = high >> 3_u32;
    let g = (high & 0x07) << 3_u32 | low >> 5_u32;
    let b = low & 0x1F;
    [r << 1_u32 | r >> 4_u32, g, b << 1_u32 | b >> 4_u32]
}

/// Converts 6-bit `[r, g, b]` components into an RGB565 pixel, dropping the least
/// significant bit of red and blue.
#[must_use]
pub const fn rgb666_to_rgb565([r, g, b]: [u8; 3]) -> u16 {
    let g = g & 0x3F;
    let high = (r & 0x3E) << 2_u32 | g >> 3_u32;
    let low = (g & 0x07) << 5_u32 | (b & 0x3E) >> 1_u32;
    u16::from_be_bytes([high, low])
}

/// A pixel the driver can send in either color depth.
trait PixelData: Copy {
    /// The bytes of the pixel in `depth`; the first `len` of the array are used.
    fn encode(self, depth: ColorDepth) -> ([u8; 3], usize);
}

impl PixelData for u16 {
    fn encode(self, depth: ColorDepth) -> ([u8; 3], usize) {
        match depth {
            ColorDepth::Bits16 => {
                let [high, low] = self.to_be_bytes();
                ([high, low, 0], 2)
            }
            ColorDepth::Bits18 => rgb565_to_rgb666(self).encode(depth),
        }
    }
}

impl PixelData for [u8; 3] {
    fn encode(self, depth: ColorDepth) -> ([u8; 3], usize) {
        // 8-bit components would wrap silently, e.g. 128 into black.
        debug_assert!(self.iter().all(|&c| c < 64), "RGB666 components are 0..=63");
        match depth {
            ColorDepth::Bits16 => rgb666_to_rgb565(self).encode(depth),
            // Components sit in the upper six bits of each byte.
            ColorDepth::Bits18 => (self.map(|c| c << 2_u32), 3),
        }
    }
}

/// The last of `len` addresses from `start`, or `None` if they do not end within
/// `limit` addresses or `len` is 0.
const fn last_address(start: u16, len: u16, limit: u16) -> Option<u16> {
    match start.checked_add(len) {
        Some(end) if len > 0 && end <= limit => end.checked_sub(1),
        _ => None,
    }
}

/// The pixel data bytes of `pixels` in `depth`.
fn pixel_bytes<P: PixelData>(
    pixels: impl IntoIterator<Item = P>,
    depth: ColorDepth,
) -> impl Iterator<Item = u8> {
    pixels.into_iter().flat_map(move |pixel| {
        let (bytes, len) = pixel.encode(depth);
        bytes.into_iter().take(len)
    })
}

/// A driver error.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<E> {
    /// The interface failed.
    Interface(E),
    /// The area, line or scroll region does not lie within the screen, or a setting is
    /// out of its range.
    OutOfBounds,
    /// The buffer length does not match the area.
    BufferLength,
}

/// The display orientation, as a rotation of the portrait panel.
///
/// The `MADCTL` values follow the common ILI9341 module layout, whose glass mirrors the
/// columns of the frame memory: [`Portrait`](Self::Portrait) sets `MX`.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Orientation {
    /// 240×320, connector at the bottom.
    #[default]
    Portrait,
    /// 320×240, rotated 90° clockwise.
    Landscape,
    /// 240×320, rotated 180°.
    PortraitFlipped,
    /// 320×240, rotated 270° clockwise.
    LandscapeFlipped,
}

impl Orientation {
    /// Whether rows and columns are exchanged (`MV`).
    #[must_use]
    pub const fn is_landscape(self) -> bool {
        matches!(self, Self::Landscape | Self::LandscapeFlipped)
    }

    /// The width and height in this orientation.
    #[must_use]
    pub const fn size(self) -> (u16, u16) {
        if self.is_landscape() {
            (HEIGHT, WIDTH)
        } else {
            (WIDTH, HEIGHT)
        }
    }

    /// Applies the orientation to `madctl`, keeping its other bits.
    #[must_use]
    pub const fn apply(
        self,
        madctl: commands::MemoryAccessControl,
    ) -> commands::MemoryAccessControl {
        let (my, mx, mv) = match self {
            Self::Portrait => (false, true, false),
            Self::Landscape => (false, false, true),
            Self::PortraitFlipped => (true, false, false),
            Self::LandscapeFlipped => (true, true, true),
        };
        madctl
            .with_row_address_order(my)
            .with_column_address_order(mx)
            .with_row_column_exchange(mv)
    }
}

/// The color filter order of the panel.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ColorOrder {
    /// Red-green-blue.
    Rgb,
    /// Blue-green-red. Most ILI9341 modules use this order.
    #[default]
    Bgr,
}

/// What the `TE` output signals (`TEON`).
///
/// `TE` goes high while the controller does not read the frame memory for the panel;
/// writing the frame memory then avoids tearing.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TearingEffect {
    /// Vertical blanking only: one pulse per frame.
    #[default]
    VBlank,
    /// Vertical and horizontal blanking: one pulse per frame and per line.
    VAndHBlank,
}

/// Waits for the rising edge of the tearing effect output `TE`: the start of vertical
/// blanking, when writing the frame memory does not tear.
///
/// Polls `te`; with the `async` feature,
/// [`asynch::wait_for_tear`] waits for the edge instead.
/// Enable `TE` first with [`Ili9341::set_tearing_effect`].
///
/// # Errors
///
/// Returns the pin error if `te` cannot be read.
pub fn wait_for_tear<P: embedded_hal::digital::InputPin>(te: &mut P) -> Result<(), P::Error> {
    while te.is_high()? {}
    while te.is_low()? {}
    Ok(())
}

interface!(
    doc = "The bus between the host and the controller.",
    spi = embedded_hal::spi::SpiDevice,
    trait_attrs = [],
    parallel_attrs = [],
    async = [],
    await = [],
);

driver!(
    doc = "ILI9341 driver.",
    interface = Interface,
    read_interface = ReadInterface,
    delay = embedded_hal::delay::DelayNs,
    async = [],
    await = [],
);
