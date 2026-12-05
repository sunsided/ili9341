//! Parameter layouts, and the commands that carry them.
//!
//! Each parameter type implements [`hardware_commands::Command`] with the opcode it goes
//! with, and [`ToBits`] with its parameter bytes, so a driver sends any of them the same way.

use bitfield_struct::bitfield;
use hardware_commands::{FromBits, ToBits};

/// Implements [`hardware_commands::Command`] for a parameter type with the opcode of a
/// [`Opcode`](crate::Opcode) variant.
macro_rules! opcode {
    ($ty:ty => $command:ident) => {
        impl hardware_commands::Command for $ty {
            type Opcode = u8;
            const OPCODE: u8 = crate::Opcode::$command.code();
        }
    };
}

/// Implements [`ToBits`] and [`FromBits`] on one parameter byte for 8-bit bitfields.
macro_rules! byte_bits {
    ($($ty:ty),* $(,)?) => {
        $(
            impl ToBits for $ty {
                type Target = [u8; 1];

                fn to_bits(&self) -> [u8; 1] {
                    [self.into_bits()]
                }
            }

            impl FromBits<[u8; 1]> for $ty {
                fn from_bits_ref(value: &[u8; 1]) -> Self {
                    let [byte] = *value;
                    Self::from_bits(byte)
                }
            }
        )*
    };
}

/// Encodes the four parameters of [`CASET`](crate::Opcode::CASET) and
/// [`PASET`](crate::Opcode::PASET): the inclusive start and end address, big-endian.
#[must_use]
pub const fn address_range(start: u16, end: u16) -> [u8; 4] {
    let [sh, sl] = start.to_be_bytes();
    let [eh, el] = end.to_be_bytes();
    [sh, sl, eh, el]
}

/// Parameter of [`MADCTL`](crate::Opcode::MADCTL) (36h): how frame memory addresses map
/// to the panel. Default after reset: `0x00`.
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct MemoryAccessControl {
    /// `MY`: row address order; mirrors rows.
    pub row_address_order: bool,
    /// `MX`: column address order; mirrors columns.
    pub column_address_order: bool,
    /// `MV`: row/column exchange; swaps rows and columns.
    pub row_column_exchange: bool,
    /// `ML`: vertical refresh order (LCD scan direction only, not the memory mapping).
    pub vertical_refresh_order: bool,
    /// `BGR`: the panel's color filter order is BGR rather than RGB.
    pub bgr: bool,
    /// `MH`: horizontal refresh order (LCD scan direction only).
    pub horizontal_refresh_order: bool,
    #[bits(2)]
    __: u8,
}

/// Parameter of [`COLMOD`](crate::Opcode::COLMOD) (3Ah): pixel formats of the RGB
/// interface (`DPI`) and the MCU interface (`DBI`). Default after reset: `0x66` (18 bit).
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct PixelFormat {
    #[bits(1)]
    __: u8,
    /// `DPI`: RGB interface format; one of the `BPP_*` values.
    #[bits(3)]
    pub dpi: u8,
    #[bits(1)]
    __: u8,
    /// `DBI`: MCU (SPI and parallel) interface format; one of the `BPP_*` values.
    #[bits(3)]
    pub dbi: u8,
}

impl PixelFormat {
    /// 16 bits per pixel (RGB565).
    pub const BPP_16: u8 = 0b101;
    /// 18 bits per pixel (RGB666).
    pub const BPP_18: u8 = 0b110;

    /// 16 bits per pixel on both interfaces: `0x55`.
    #[must_use]
    pub const fn rgb565() -> Self {
        Self::new().with_dpi(Self::BPP_16).with_dbi(Self::BPP_16)
    }
}

/// Response of [`RDDPM`](crate::Opcode::RDDPM) (0Ah): the display power mode. Default
/// after reset: `0x08`.
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct PowerMode {
    /// `D7`: the booster is on and working.
    pub booster_on: bool,
    /// `D6`: idle mode (8 colors) is on.
    pub idle_mode: bool,
    /// `D5`: partial mode is on.
    pub partial_mode: bool,
    /// `D4`: the controller is out of sleep mode.
    pub sleep_out: bool,
    /// `D3`: normal display mode is on.
    pub normal_mode: bool,
    /// `D2`: the display output is on.
    pub display_on: bool,
    #[bits(2)]
    __: u8,
}

/// Response of [`RDDIM`](crate::Opcode::RDDIM) (0Dh): the display image mode.
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct ImageMode {
    /// `D7`: vertical scrolling is on.
    pub vertical_scrolling: bool,
    /// `D6`: unused.
    #[bits(1)]
    __: u8,
    /// `D5`: display inversion is on.
    pub inversion: bool,
    /// `D4`–`D3`: all pixels on / off, always 0.
    #[bits(2)]
    __: u8,
    /// `D2`–`D0`: the gamma curve.
    #[bits(3)]
    pub gamma_curve: u8,
}

/// Response of [`RDDSM`](crate::Opcode::RDDSM) (0Eh): the display signal mode.
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct SignalMode {
    /// `D7`: the tearing effect output is on.
    pub tearing_effect: bool,
    /// `D6`: the tearing effect mode: set for vertical and horizontal blanking.
    pub tearing_effect_mode: bool,
    /// `D5`–`D0`: RGB interface signals, not modeled here.
    #[bits(6)]
    __: u8,
}

/// Response of [`RDDSDR`](crate::Opcode::RDDSDR) (0Fh): the self-diagnostic result.
#[bitfield(u8, order = Msb, defmt = cfg(feature = "defmt"))]
#[derive(PartialEq, Eq)]
pub struct SelfDiagnostic {
    /// `D7`: the register values loaded correctly.
    pub register_loading: bool,
    /// `D6`: the display works.
    pub functionality: bool,
    /// `D5`–`D0`: unused.
    #[bits(6)]
    __: u8,
}

byte_bits!(
    MemoryAccessControl,
    PixelFormat,
    PowerMode,
    ImageMode,
    SignalMode,
    SelfDiagnostic,
);
opcode!(MemoryAccessControl => MADCTL);
opcode!(PixelFormat => COLMOD);

/// Defines a command whose parameters are an inclusive `start`/`end` pair of 16-bit
/// addresses, big-endian.
macro_rules! address_range_command {
    ($(#[$doc:meta])* $name:ident => $command:ident) => {
        $(#[$doc])*
        #[derive(Debug, Copy, Clone, PartialEq, Eq)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $name {
            /// The first address.
            pub start: u16,
            /// The last address, inclusive.
            pub end: u16,
        }

        opcode!($name => $command);

        impl ToBits for $name {
            type Target = [u8; 4];

            fn to_bits(&self) -> [u8; 4] {
                address_range(self.start, self.end)
            }
        }
    };
}

address_range_command!(
    /// [`CASET`](crate::Opcode::CASET) (2Ah): the column address window.
    ColumnAddressSet => CASET
);
address_range_command!(
    /// [`PASET`](crate::Opcode::PASET) (2Bh): the page (row) address window.
    PageAddressSet => PASET
);
address_range_command!(
    /// [`PTLAR`](crate::Opcode::PTLAR) (30h): the partial area, in frame memory lines.
    /// With `end < start`, the area wraps around the bottom.
    PartialArea => PTLAR
);

/// [`VSCRDEF`](crate::Opcode::VSCRDEF) (33h): the vertical scrolling area, in frame
/// memory lines. The three parts add up to [`HEIGHT`](crate::HEIGHT) on the real chip.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct VerticalScrollingDefinition {
    /// `TFA`: the fixed lines at the top.
    pub top_fixed: u16,
    /// `VSA`: the scrolling lines.
    pub scrolling: u16,
    /// `BFA`: the fixed lines at the bottom.
    pub bottom_fixed: u16,
}

opcode!(VerticalScrollingDefinition => VSCRDEF);

impl ToBits for VerticalScrollingDefinition {
    type Target = [u8; 6];

    fn to_bits(&self) -> [u8; 6] {
        let [t0, t1] = self.top_fixed.to_be_bytes();
        let [s0, s1] = self.scrolling.to_be_bytes();
        let [b0, b1] = self.bottom_fixed.to_be_bytes();
        [t0, t1, s0, s1, b0, b1]
    }
}

/// Defines a command whose parameter is one 16-bit line number, big-endian.
macro_rules! line_command {
    ($(#[$doc:meta])* $name:ident => $command:ident) => {
        $(#[$doc])*
        #[derive(Debug, Copy, Clone, PartialEq, Eq)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $name {
            /// The frame memory line.
            pub line: u16,
        }

        opcode!($name => $command);

        impl ToBits for $name {
            type Target = [u8; 2];

            fn to_bits(&self) -> [u8; 2] {
                self.line.to_be_bytes()
            }
        }
    };
}

line_command!(
    /// [`VSCRSADD`](crate::Opcode::VSCRSADD) (37h): the frame memory line shown right
    /// below the top fixed area.
    VerticalScrollingStart => VSCRSADD
);
line_command!(
    /// [`SET_TEAR_SCANLINE`](crate::Opcode::SET_TEAR_SCANLINE) (44h): the panel line at
    /// which `TE` goes high.
    TearScanline => SET_TEAR_SCANLINE
);

/// [`TEON`](crate::Opcode::TEON) (35h): turns the tearing effect output on.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TearingEffectOn {
    /// `M`: signal horizontal blanking too, not only vertical blanking.
    pub horizontal_blanking: bool,
}

opcode!(TearingEffectOn => TEON);

impl ToBits for TearingEffectOn {
    type Target = [u8; 1];

    fn to_bits(&self) -> [u8; 1] {
        [u8::from(self.horizontal_blanking)]
    }
}

/// [`FRMCTR1`](crate::Opcode::FRMCTR1) (B1h): the frame rate in normal mode.
///
/// Frame rate = 615 kHz / (2^`division` × `clocks_per_line` × 324 lines).
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct FrameRateControl {
    /// `DIVA` (`0..=3`): divides the oscillator by `2^division`. Sent masked to 2 bits.
    pub division: u8,
    /// `RTNA` (`16..=31`): clocks per line. Sent masked to 5 bits.
    pub clocks_per_line: u8,
}

opcode!(FrameRateControl => FRMCTR1);

impl ToBits for FrameRateControl {
    type Target = [u8; 2];

    fn to_bits(&self) -> [u8; 2] {
        [self.division & 0x03, self.clocks_per_line & 0x1F]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn madctl_bits() {
        let madctl = MemoryAccessControl::new()
            .with_column_address_order(true)
            .with_bgr(true);
        assert_eq!(madctl.into_bits(), 0x48);
        assert!(MemoryAccessControl::from_bits(0x80).row_address_order());
        assert!(MemoryAccessControl::from_bits(0x20).row_column_exchange());
    }

    #[test]
    fn pixel_format_bits() {
        assert_eq!(PixelFormat::rgb565().into_bits(), 0x55);
        assert_eq!(PixelFormat::from_bits(0x66).dbi(), PixelFormat::BPP_18);
    }

    #[test]
    fn power_mode_bits() {
        let mode = PowerMode::from_bits(0x9C);
        assert!(mode.booster_on() && mode.sleep_out() && mode.normal_mode() && mode.display_on());
        assert!(!mode.idle_mode() && !mode.partial_mode());
    }

    #[test]
    fn commands_carry_opcode_and_parameters() {
        use hardware_commands::Command as _;

        let madctl = MemoryAccessControl::from_bits(0x48);
        assert_eq!(MemoryAccessControl::OPCODE, 0x36, "MADCTL opcode");
        assert_eq!(madctl.to_bits(), [0x48], "MADCTL parameter");
        assert_eq!(PixelFormat::OPCODE, 0x3A, "COLMOD opcode");
        let window = ColumnAddressSet {
            start: 1,
            end: 0x013F,
        };
        assert_eq!(ColumnAddressSet::OPCODE, 0x2A, "CASET opcode");
        assert_eq!(
            window.to_bits(),
            [0x00, 0x01, 0x01, 0x3F],
            "CASET parameters"
        );
        let area = VerticalScrollingDefinition {
            top_fixed: 10,
            scrolling: 300,
            bottom_fixed: 10,
        };
        assert_eq!(
            area.to_bits(),
            [0, 10, 0x01, 0x2C, 0, 10],
            "VSCRDEF parameters"
        );
        let te = TearingEffectOn {
            horizontal_blanking: true,
        };
        assert_eq!(te.to_bits(), [1], "TEON parameter");
        let rate = FrameRateControl {
            division: 0,
            clocks_per_line: 0x18,
        };
        assert_eq!(rate.to_bits(), [0x00, 0x18], "FRMCTR1 parameters");
    }

    #[test]
    fn address_range_is_big_endian() {
        assert_eq!(address_range(0x0012, 0x013F), [0x00, 0x12, 0x01, 0x3F]);
    }
}
