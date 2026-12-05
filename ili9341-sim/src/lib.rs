//! # Ilitek ILI9341 behavioral model
//!
//! A command-level model of the ILI9341 TFT LCD controller, used in two places:
//!
//! - in host tests of the `ili9341-ng` driver, where it decodes the command stream of the
//!   4-wire SPI interface ([`FakeSpi`] plus a [`SimPin`] as `D/CX`) and of the 8-bit and
//!   16-bit 8080-I parallel interfaces ([`SimPin`]s as data lines, `D/CX` and `WRX`), and
//! - wrapped into a [Wokwi](https://wokwi.com) custom chip (`sim/wokwi-chip`), which
//!   shows [`Ili9341Model::panel_pixel`] on its display.
//!
//! The model implements the 18-bit frame memory, the column and page address window,
//! `MADCTL` address mapping, 16-bit and 18-bit pixel data, sleep, display, inversion,
//! partial and scroll state, hardware and software reset, and the command timing rules
//! of the datasheet: commands sent too early after a reset or sleep transition are
//! ignored and counted, as the real chip ignores them.
//!
//! It answers the read commands `RDDIDIF`, `RDDST`, `RDDPM`, `RDDMADCTL`, `RDDCOLMOD`,
//! `RDDIM`, `RDDSM`, `RDDSDR`, `RDID1`–`RDID3`, `GET_SCANLINE` and `RAMRD` with the
//! datasheet's dummy cycles: over SPI, and on the parallel bus through `RDX`
//! ([`Line::Rd`], [`Ili9341Model::data_out`]).
//!
//! The panel refresh runs on the model's clock at the frame rate set by `FRMCTR1`
//! ([`Ili9341Model::scanline`]), and drives `TE` ([`Line::Te`],
//! [`Ili9341Model::te_level`]).
//!
//! ## Assumptions
//!
//! - 16-bit pixels are expanded to the 18-bit frame memory by copying the most
//!   significant bit of red and blue into their least significant bit. The real chip
//!   uses its color lookup table (`RGBSET`), whose content the datasheet leaves undefined
//!   after a hardware reset.
//! - The 16-bit bus uses the default 18-bit transfer mode (`MDT = 00`): two bytes of the
//!   8-bit pixel stream per word.
//! - `MADCTL` `ML` (vertical refresh order) is ignored for scrolling and partial mode.
//! - Frame memory reads on the 16-bit bus return the 8-bit read byte stream two bytes per
//!   word, first byte on `D[15:8]`, like writes.
//! - The panel shows frame memory as Wokwi's built-in ILI9341 part does: memory column 0
//!   is the leftmost panel column, memory line 0 the bottom panel line. With the
//!   driver's `MADCTL` values, the four orientations then look the same on both parts.
//! - Areas the panel does not show (display off, sleep, outside the partial area) are
//!   black.
//! - A frame is 320 display lines followed by 4 blanking lines (the `PRCTR` defaults,
//!   2 front and 2 back porch lines), each `RTNA << DIVA` cycles of a 615 kHz oscillator
//!   (`FRMCTR1`). Scanlines count from the first display line, `0..324`.
//! - `TE` is high during the blanking lines while the tearing effect is on and the
//!   controller is out of sleep, in both `TEON` modes: the horizontal pulses of mode 1
//!   and the tear scanline (`STE`) are not modeled.
//! - Over SPI, reads of more than one byte (`RDDIDIF`, `RDDST`, `GET_SCANLINE`) start
//!   with a dummy clock; the datasheet shows this for the 24- and 32-bit reads.

#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod pins;

pub use pins::{Line, SimPin, TE_POLL_NS};

use fake_bus::{Clock, SpiTarget};
use ili9341_commands::{HEIGHT, MemoryAccessControl, Opcode, PixelFormat, PowerMode, WIDTH};

/// An SPI device with an [`Ili9341Model`] attached; pair it with a [`SimPin`] on
/// [`Line::Dc`].
pub type FakeSpi<'a> = fake_bus::FakeSpi<'a, Ili9341Model>;

/// The display identification the model returns for `RDDIDIF`. Real modules return
/// module-specific values.
pub const MODEL_DISPLAY_ID: [u8; 3] = [0x8A, 0x93, 0x41];

/// The bus the model listens on, as strapped by the `IM[3:0]` pins.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum InterfaceMode {
    /// 4-wire SPI (`IM = 0110`).
    Spi,
    /// 8-bit 8080-I parallel (`IM = 0000`).
    Parallel8,
    /// 16-bit 8080-I parallel (`IM = 0001`).
    Parallel16,
}

/// How long the chip ignores commands after a reset, `SLPIN` or `SLPOUT`, in nanoseconds.
const BUSY_NS: u64 = 5_000_000;

/// The minimum time from a reset, `SLPIN` or `SLPOUT` to the next sleep transition, in
/// nanoseconds.
const SLEEP_TOGGLE_NS: u64 = 120_000_000;

/// The internal oscillator frequency, in Hz.
const OSCILLATOR_HZ: u64 = 615_000;

/// The blanking lines per frame: front and back porch.
const BLANKING_LINES: u16 = 4;

/// The most parameters any command takes (`PGAMCTRL`, `NGAMCTRL`).
const MAX_PARAMETERS: usize = 15;

/// The pixels of the frame memory.
#[expect(
    clippy::as_conversions,
    reason = "u16 to usize only widens; `usize::from` is not const"
)]
const PIXELS: usize = WIDTH as usize * HEIGHT as usize;

/// The last memory column.
const LAST_COLUMN: u16 = WIDTH - 1;

/// The last memory line.
const LAST_LINE: u16 = HEIGHT - 1;

/// The lines of one frame: display lines plus blanking lines.
const FRAME_LINES: u16 = HEIGHT + BLANKING_LINES;

/// The low byte of a bus word: commands and parameters use `D[7:0]`.
const fn low_byte(word: u16) -> u8 {
    let [_, low] = word.to_be_bytes();
    low
}

/// A read in progress on the SPI bus; it ends when chip select deasserts.
#[derive(Debug, Copy, Clone)]
enum Read {
    /// A fixed response, sent byte by byte.
    Bytes {
        /// The response bytes; only the first `len` are sent.
        data: [u8; 6],
        /// The length of the response.
        len: u8,
        /// The index of the next byte to send.
        pos: u8,
    },
    /// `RAMRD`: one dummy byte, then three bytes per pixel from the write pointer on.
    Memory {
        /// The dummy byte is still to come.
        dummy: bool,
        /// The bytes of the current pixel.
        pixel: [u8; 3],
        /// The index of the next byte of `pixel`; 3 loads the next pixel.
        pos: u8,
    },
}

/// The behavioral model of an ILI9341.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool models one independent pin level or chip mode flag of the datasheet"
)]
pub struct Ili9341Model {
    /// The bus the model listens on.
    mode: InterfaceMode,
    /// 6-bit `[r, g, b]` per pixel.
    gram: [[u8; 3]; PIXELS],
    /// The model time, in nanoseconds.
    now_ns: u64,
    /// The model ignores commands until this time.
    busy_until_ns: u64,
    /// The model ignores `SLPIN` and `SLPOUT` until this time.
    sleep_toggle_at_ns: u64,
    /// The count of commands that came too early.
    ignored_commands: u32,

    // Pin state, driven by `SimPin`s.
    /// The level of `D/CX`.
    dc: bool,
    /// The level of `WRX`.
    wr: bool,
    /// The level of `RDX`.
    rd: bool,
    /// `RESX` is low.
    in_reset: bool,
    /// The levels the host drives onto the data lines.
    data: u16,
    /// The word the controller drives onto the data lines during a read.
    data_out: u16,

    // Command decoding.
    /// The command that takes the next data words, if any.
    command: Option<u8>,
    /// The parameters received for `command` so far.
    parameters: [u8; MAX_PARAMETERS],
    /// The count of valid bytes in `parameters`.
    parameter_count: usize,
    /// The last parameters and their count, per command code.
    last_parameters: [([u8; MAX_PARAMETERS], u8); 256],
    /// The bytes of the pixel received so far.
    pixel_bytes: [u8; 3],
    /// The count of valid bytes in `pixel_bytes`.
    pixel_byte_count: usize,
    /// The read in progress, if any.
    read: Option<Read>,

    // Controller state.
    /// The `MADCTL` value.
    madctl: MemoryAccessControl,
    /// The `COLMOD` value.
    colmod: u8,
    /// Sleep mode is on.
    sleeping: bool,
    /// The display output is on.
    display_on: bool,
    /// Display inversion is on.
    inverted: bool,
    /// Idle mode (8 colors) is on.
    idle: bool,
    /// The tearing effect output is on.
    tearing_effect: bool,
    /// `FRMCTR1`: the division ratio `DIVA` and the clocks per line `RTNA`.
    frame_control: (u8, u8),
    /// The counter behind [`Ili9341Model::timing_changes`].
    timing_changes: u64,
    /// The counter behind [`Ili9341Model::spi_transactions`].
    spi_transactions: u64,
    /// The column window (`CASET`): start and end, inclusive.
    columns: (u16, u16),
    /// The page window (`PASET`): start and end, inclusive.
    pages: (u16, u16),
    /// The memory write and read pointer: column and page.
    pointer: (u16, u16),
    /// Partial mode is on.
    partial_mode: bool,
    /// The partial area (`PTLAR`): start and end line, inclusive.
    partial_area: (u16, u16),
    /// Vertical scroll mode is on.
    scrolling: bool,
    /// Top fixed, scrolling and bottom fixed lines.
    scroll_area: (u16, u16, u16),
    /// The scroll start line (`VSCRSADD`).
    scroll_start: u16,
    /// The counter behind [`Ili9341Model::changes`].
    changes: u64,
}

impl Ili9341Model {
    /// Creates a model listening on the specified bus, in the reset state, with the
    /// supply settled: it accepts commands right away.
    #[must_use]
    #[expect(
        clippy::large_stack_arrays,
        reason = "the model holds the 230 KB frame memory by value; no_std has no heap. Hosts box it or use a large stack"
    )]
    pub fn new(mode: InterfaceMode) -> Self {
        let mut model = Self {
            mode,
            gram: [[0; 3]; PIXELS],
            now_ns: 0,
            busy_until_ns: 0,
            sleep_toggle_at_ns: 0,
            ignored_commands: 0,
            dc: true,
            wr: true,
            rd: true,
            in_reset: false,
            data: 0,
            data_out: 0,
            command: None,
            parameters: [0; MAX_PARAMETERS],
            parameter_count: 0,
            last_parameters: [([0; MAX_PARAMETERS], 0); 256],
            pixel_bytes: [0; 3],
            pixel_byte_count: 0,
            read: None,
            madctl: MemoryAccessControl::new(),
            colmod: 0,
            sleeping: true,
            display_on: false,
            inverted: false,
            idle: false,
            tearing_effect: false,
            frame_control: (0, 0x1B),
            timing_changes: 0,
            spi_transactions: 0,
            columns: (0, 0),
            pages: (0, 0),
            pointer: (0, 0),
            partial_mode: false,
            partial_area: (0, 0),
            scrolling: false,
            scroll_area: (0, 0, 0),
            scroll_start: 0,
            changes: 0,
        };
        model.reset();
        (model.busy_until_ns, model.sleep_toggle_at_ns) = (0, 0);
        model
    }

    /// The frame memory pixel at a memory column (`0..240`) and row (`0..320`) as RGB565,
    /// unaffected by `MADCTL`. Red and blue lose their least significant bit.
    #[must_use]
    pub fn gram(&self, column: u16, row: u16) -> u16 {
        let [r, g, b] = self.gram_rgb666(column, row);
        (u16::from(r >> 1) << 11) | (u16::from(g) << 5) | u16::from(b >> 1)
    }

    /// The frame memory pixel at a memory column and row as 6-bit `[r, g, b]`; black
    /// outside the frame memory.
    #[must_use]
    pub fn gram_rgb666(&self, column: u16, row: u16) -> [u8; 3] {
        pixel_index(column, row)
            .and_then(|index| self.gram.get(index))
            .copied()
            .unwrap_or([0; 3])
    }

    /// The `MADCTL` value.
    #[must_use]
    pub fn madctl(&self) -> MemoryAccessControl {
        self.madctl
    }

    /// The `COLMOD` value.
    #[must_use]
    pub fn colmod(&self) -> u8 {
        self.colmod
    }

    /// Whether the controller is in sleep mode.
    #[must_use]
    pub fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    /// Whether the display output is on.
    #[must_use]
    pub fn is_display_on(&self) -> bool {
        self.display_on
    }

    /// Whether display inversion is on.
    #[must_use]
    pub fn is_inverted(&self) -> bool {
        self.inverted
    }

    /// Whether idle mode (8 colors) is on.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Whether the tearing effect output is on; [`parameters`](Self::parameters) of
    /// `TEON` hold its mode.
    #[must_use]
    pub fn is_tearing_effect_on(&self) -> bool {
        self.tearing_effect
    }

    /// The scanline the panel refresh is at: `0..320` while it shows a line, `320..324`
    /// during vertical blanking.
    #[must_use]
    pub fn scanline(&self) -> u16 {
        // `line_ns` is never 0, and the remainder is below `FRAME_LINES`.
        let line = self.now_ns.checked_div(self.line_ns()).unwrap_or(0);
        let line = line.checked_rem(u64::from(FRAME_LINES)).unwrap_or(0);
        u16::try_from(line).unwrap_or(0)
    }

    /// The duration of one scanline, in nanoseconds.
    #[must_use]
    pub fn line_ns(&self) -> u64 {
        let (division, clocks) = self.frame_control;
        // `RTNA` below 16 clocks is inhibited; the model treats it as 16.
        let clock_ns = (u64::from(clocks.max(16)) << division).saturating_mul(1_000_000_000);
        clock_ns.checked_div(OSCILLATOR_HZ).unwrap_or(0)
    }

    /// The level of the `TE` output: high during vertical blanking while the tearing
    /// effect is on and the controller is out of sleep.
    #[must_use]
    pub fn te_level(&self) -> bool {
        self.tearing_effect && !self.sleeping && self.scanline() >= HEIGHT
    }

    /// How long until the next `TE` edge, in nanoseconds, or `None` while `TE` stays
    /// low.
    #[must_use]
    pub fn next_te_edge_ns(&self) -> Option<u64> {
        if !self.tearing_effect || self.sleeping {
            return None;
        }
        let line = self.line_ns();
        let frame = line.saturating_mul(u64::from(FRAME_LINES));
        let position = self.now_ns.checked_rem(frame).unwrap_or(0);
        let blanking = line.saturating_mul(u64::from(HEIGHT));
        let next = if position < blanking { blanking } else { frame };
        Some(next.saturating_sub(position))
    }

    /// A counter that increases whenever the `TE` timing may change: tearing effect
    /// on or off, frame rate, sleep and reset.
    #[must_use]
    pub fn timing_changes(&self) -> u64 {
        self.timing_changes
    }

    /// How many SPI transactions (chip select cycles) the model saw through [`FakeSpi`].
    #[must_use]
    pub fn spi_transactions(&self) -> u64 {
        self.spi_transactions
    }

    /// Whether partial mode is on.
    #[must_use]
    pub fn is_partial_mode(&self) -> bool {
        self.partial_mode
    }

    /// Whether vertical scroll mode is on.
    #[must_use]
    pub fn is_scrolling(&self) -> bool {
        self.scrolling
    }

    /// The frame memory line the panel shows at display line `line` (`0..320`), after
    /// scrolling; `None` outside the partial area in partial mode.
    #[must_use]
    pub fn panel_line(&self, line: u16) -> Option<u16> {
        if line >= HEIGHT {
            return None;
        }
        if self.partial_mode {
            let (start, end) = self.partial_area;
            let inside = if start <= end {
                (start..=end).contains(&line)
            } else {
                line >= start || line <= end
            };
            if !inside {
                return None;
            }
        }
        let (top, scrolling, _) = self.scroll_area;
        if self.scrolling && scrolling > 0 && (top..top.saturating_add(scrolling)).contains(&line) {
            // u16 operands: the i32 sums cannot overflow.
            let offset = i32::from(self.scroll_start)
                .wrapping_sub(i32::from(top))
                .wrapping_add(i32::from(line.wrapping_sub(top)));
            let offset = u16::try_from(offset.rem_euclid(i32::from(scrolling))).ok()?;
            return Some(top.saturating_add(offset));
        }
        Some(line)
    }

    /// The pixel the panel shows at column `x` (`0..240`) and row `y` (`0..320`, top
    /// down) as 6-bit `[r, g, b]`, after scrolling, partial mode, display on/off, sleep
    /// inversion and idle mode. `None` outside the panel.
    #[must_use]
    pub fn panel_pixel(&self, x: u16, y: u16) -> Option<[u8; 3]> {
        if x >= WIDTH || y >= HEIGHT {
            return None;
        }
        if !self.display_on || self.sleeping {
            return Some([0; 3]);
        }
        // Display line 0 is the bottom panel row.
        let Some(line) = self.panel_line(LAST_LINE.saturating_sub(y)) else {
            return Some([0; 3]);
        };
        let mut pixel = self.gram_rgb666(x, line);
        if self.idle {
            pixel = pixel.map(|c| if c & 0x20 != 0 { 63 } else { 0 });
        }
        Some(if self.inverted {
            pixel.map(|c| 63_u8.saturating_sub(c))
        } else {
            pixel
        })
    }

    /// A counter that increases with every word received and every reset; unchanged
    /// means the panel shows the same picture.
    #[must_use]
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Drives the active-low `RESX` line. Releasing it resets the controller; while it is
    /// low, the controller ignores the bus.
    pub fn set_reset_line(&mut self, high: bool) {
        let released = high && self.in_reset;
        self.in_reset = !high;
        if released {
            self.reset();
        }
    }

    /// Whether an SPI read is in progress: the controller ignores `SDI` and shifts out
    /// [`spi_read_byte`](Self::spi_read_byte).
    #[must_use]
    pub fn spi_reading(&self) -> bool {
        self.read.is_some()
    }

    /// The word the controller drives onto the parallel data lines while `RDX` is low:
    /// the next word of the read in progress, taken at the falling edge of `RDX`.
    #[must_use]
    pub fn data_out(&self) -> u16 {
        self.data_out
    }

    /// Drives the `RDX` line. On the parallel bus, its falling edge puts the next word of
    /// the read in progress on [`data_out`](Self::data_out).
    pub fn set_read_line(&mut self, high: bool) {
        let falling = !high && self.rd;
        self.rd = high;
        if falling && self.mode != InterfaceMode::Spi && !self.in_reset {
            self.parallel_read();
        }
    }

    /// Ends an SPI read; chip select deasserting does this.
    pub fn spi_end_read(&mut self) {
        self.read = None;
    }

    /// The parameters last sent with a command, also for commands the model does not
    /// otherwise implement. Pixel data is not recorded.
    #[must_use]
    pub fn parameters(&self, command: u8) -> &[u8] {
        self.last_parameters
            .get(usize::from(command))
            .and_then(|(parameters, count)| parameters.get(..usize::from(*count)))
            .unwrap_or(&[])
    }

    /// How many commands were ignored because they came too early after a reset or a
    /// sleep transition.
    #[must_use]
    pub fn ignored_commands(&self) -> u32 {
        self.ignored_commands
    }

    /// Resets the controller to its default state. The frame memory is kept, as its
    /// content is undefined after a reset.
    pub fn reset(&mut self) {
        self.madctl = MemoryAccessControl::new();
        self.colmod = 0x66;
        self.sleeping = true;
        self.display_on = false;
        self.inverted = false;
        self.idle = false;
        self.tearing_effect = false;
        self.frame_control = (0, 0x1B);
        self.timing_changes = self.timing_changes.wrapping_add(1);
        self.columns = (0, LAST_COLUMN);
        self.pages = (0, LAST_LINE);
        self.partial_mode = false;
        self.partial_area = (0, LAST_LINE);
        self.scrolling = false;
        self.scroll_area = (0, HEIGHT, 0);
        self.scroll_start = 0;
        self.command = None;
        self.pixel_byte_count = 0;
        self.read = None;
        self.changes = self.changes.wrapping_add(1);
        self.start_timing(true);
    }

    /// Starts the busy period after a reset or sleep transition.
    fn start_timing(&mut self, sleep_toggle: bool) {
        self.busy_until_ns = self.now_ns.saturating_add(BUSY_NS);
        if sleep_toggle {
            self.sleep_toggle_at_ns = self.now_ns.saturating_add(SLEEP_TOGGLE_NS);
        }
    }

    /// Receives one word from the bus: a command byte with `D/CX` low, otherwise a
    /// parameter byte or pixel data.
    ///
    /// SPI and the 8-bit bus deliver bytes; the 16-bit bus delivers words, of which
    /// commands and parameters use the low byte, and pixel data both bytes, high first.
    pub fn receive(&mut self, word: u16, dc: bool) {
        if self.in_reset {
            return;
        }
        self.changes = self.changes.wrapping_add(1);
        if dc {
            self.receive_data(word);
        } else {
            self.receive_command(low_byte(word));
        }
    }

    /// Receives a command byte: ends any read or data stream, then runs the command.
    /// Commands that come too early after a reset or sleep transition are ignored.
    fn receive_command(&mut self, code: u8) {
        // A command ends a parallel read.
        self.read = None;
        self.command = None;
        self.parameter_count = 0;
        self.pixel_byte_count = 0;

        if self.now_ns < self.busy_until_ns {
            self.ignore_command();
            return;
        }

        if !self.run_mode_command(code) && !self.respond_to_read(code) {
            self.run_data_command(code);
        }
    }

    /// Counts a command that came too early.
    fn ignore_command(&mut self) {
        self.ignored_commands = self.ignored_commands.wrapping_add(1);
    }

    /// Runs a command without parameters that changes a mode. Returns `false` for other
    /// commands.
    fn run_mode_command(&mut self, code: u8) -> bool {
        match code {
            c if c == Opcode::SWRESET.code() => self.reset(),
            c if c == Opcode::SLPOUT.code() || c == Opcode::SLPIN.code() => {
                self.toggle_sleep(c == Opcode::SLPIN.code());
            }
            c if c == Opcode::DISPON.code() => self.display_on = true,
            c if c == Opcode::DISPOFF.code() => self.display_on = false,
            c if c == Opcode::INVON.code() => self.inverted = true,
            c if c == Opcode::INVOFF.code() => self.inverted = false,
            c if c == Opcode::IDMON.code() => self.idle = true,
            c if c == Opcode::IDMOFF.code() => self.idle = false,
            c if c == Opcode::TEOFF.code() => {
                self.tearing_effect = false;
                self.timing_changes = self.timing_changes.wrapping_add(1);
            }
            c if c == Opcode::PTLON.code() => (self.partial_mode, self.scrolling) = (true, false),
            c if c == Opcode::NORON.code() => (self.partial_mode, self.scrolling) = (false, false),
            _ => return false,
        }

        true
    }

    /// Enters (`SLPIN`) or leaves (`SLPOUT`) sleep mode, unless the last sleep
    /// transition or reset was less than 120 ms ago.
    fn toggle_sleep(&mut self, sleep: bool) {
        if self.now_ns < self.sleep_toggle_at_ns {
            self.ignore_command();
            return;
        }

        self.sleeping = sleep;
        self.timing_changes = self.timing_changes.wrapping_add(1);
        self.start_timing(true);
    }

    /// Starts a command that takes data words: `TEON`, `RAMWR` and every command with
    /// parameters.
    fn run_data_command(&mut self, code: u8) {
        if code == Opcode::TEON.code() {
            self.tearing_effect = true;
            self.timing_changes = self.timing_changes.wrapping_add(1);
        } else if code == Opcode::RAMWR.code() {
            self.pointer = (self.columns.0, self.pages.0);
        }

        self.command = Some(code);
    }

    /// Starts the response to a read command. Returns `false` for other commands.
    fn respond_to_read(&mut self, code: u8) -> bool {
        match code {
            c if c == Opcode::RAMRD.code() => {
                self.pointer = (self.columns.0, self.pages.0);
                self.read = Some(Read::Memory {
                    dummy: true,
                    pixel: [0; 3],
                    pos: 3,
                });
            }
            c if c == Opcode::RDDIDIF.code() => self.respond_wide(&MODEL_DISPLAY_ID),
            c if c == Opcode::RDDST.code() => {
                let status = self.display_status().to_be_bytes();
                self.respond_wide(&status);
            }
            c if c == Opcode::GET_SCANLINE.code() => {
                let line = self.scanline().to_be_bytes();
                self.respond_wide(&line);
            }
            c if c == Opcode::RDID1.code() => self.respond(&MODEL_DISPLAY_ID[..1]),
            c if c == Opcode::RDID2.code() => self.respond(&MODEL_DISPLAY_ID[1..2]),
            c if c == Opcode::RDID3.code() => self.respond(&MODEL_DISPLAY_ID[2..]),
            _ => return self.respond_to_status_read(code),
        }

        true
    }

    /// Starts the response to an 8-bit status read. Returns `false` for other commands.
    fn respond_to_status_read(&mut self, code: u8) -> bool {
        let status = match code {
            c if c == Opcode::RDDIM.code() => self.image_mode(),
            c if c == Opcode::RDDSM.code() => self.signal_mode(),
            c if c == Opcode::RDDPM.code() => self.power_mode().into_bits(),
            c if c == Opcode::RDDMADCTL.code() => self.madctl.into_bits(),
            c if c == Opcode::RDDCOLMOD.code() => self.colmod,
            c if c == Opcode::RDDSDR.code() => {
                if self.sleeping {
                    0x00
                } else {
                    0xC0
                }
            }
            _ => return false,
        };

        self.respond(&[status]);
        true
    }

    /// The display image mode (`RDDIM`): inversion and the gamma curve.
    fn image_mode(&self) -> u8 {
        let gamma = self.parameters(Opcode::GAMSET.code()).first().copied();
        // GC0 (gamma curve 1) is the reset value; `GAMSET` takes it as bit 0.
        let curve = gamma.map_or(0, |g| u8::try_from(g.trailing_zeros().min(3)).unwrap_or(3));
        u8::from(self.inverted) << 5_u32 | curve
    }

    /// The display signal mode (`RDDSM`): tearing effect on and its mode.
    fn signal_mode(&self) -> u8 {
        let mode = self.parameters(Opcode::TEON.code()).first().copied();
        let line_mode = mode.unwrap_or(0) & 1;
        u8::from(self.tearing_effect) << 7_u32 | line_mode << 6_u32
    }

    /// The display power mode (`RDDPM`).
    fn power_mode(&self) -> PowerMode {
        PowerMode::new()
            .with_booster_on(!self.sleeping)
            .with_idle_mode(self.idle)
            .with_partial_mode(self.partial_mode)
            .with_sleep_out(!self.sleeping)
            .with_normal_mode(!self.partial_mode)
            .with_display_on(self.display_on)
    }

    /// Starts sending a response of more than one byte. Over SPI, a dummy clock precedes
    /// it; on the parallel bus, a dummy word.
    fn respond_wide(&mut self, response: &[u8]) {
        if self.mode != InterfaceMode::Spi {
            return self.respond(response);
        }
        // The dummy bit shifts everything right; the last bit spills into one more byte.
        let mut data = [0_u8; 5];
        let mut carry = 0_u8;
        let bytes = response.iter().copied().chain(core::iter::once(0));
        for (out, byte) in data.iter_mut().zip(bytes) {
            *out = carry | byte >> 1_u32;
            carry = byte << 7_u32;
        }

        let len = response.len().saturating_add(1).min(data.len());
        self.respond(data.get(..len).unwrap_or(&data));
    }

    /// The display status (`RDDST`), after the datasheet's bit layout: booster, `MADCTL`
    /// `MY`–`MH`, the interface pixel format, idle, partial, sleep out, normal mode,
    /// vertical scrolling, inversion, display on, tearing effect on and its mode.
    fn display_status(&self) -> u32 {
        let madctl = u32::from(self.madctl.into_bits() >> 2_u32);
        let format = u32::from(PixelFormat::from_bits(self.colmod).dbi());
        let mode = self.parameters(Opcode::TEON.code()).first().copied();
        let bit = |on: bool, n: u32| u32::from(on) << n;
        bit(!self.sleeping, 31)
            | madctl << 25
            | format << 20
            | bit(self.idle, 19)
            | bit(self.partial_mode, 18)
            | bit(!self.sleeping, 17)
            | bit(!self.partial_mode, 16)
            | bit(self.scrolling, 15)
            | bit(self.inverted, 13)
            | bit(self.display_on, 10)
            | bit(self.tearing_effect, 9)
            | bit(mode.unwrap_or(0) & 1 != 0, 5)
    }

    /// Starts sending a fixed response on the next reads. On the parallel bus, a dummy
    /// word precedes it.
    fn respond(&mut self, response: &[u8]) {
        let dummy = usize::from(self.mode != InterfaceMode::Spi);
        let mut data = [0_u8; 6];
        for (out, &byte) in data.iter_mut().skip(dummy).zip(response) {
            *out = byte;
        }

        let len = dummy.saturating_add(response.len()).min(data.len());
        let len = u8::try_from(len).unwrap_or(0);
        self.read = Some(Read::Bytes { data, len, pos: 0 });
    }

    /// The next byte of the SPI read in progress, or `0` without one.
    pub fn spi_read_byte(&mut self) -> u8 {
        self.read_byte()
    }

    /// Takes the next word of a parallel read: `RDX` falling.
    fn parallel_read(&mut self) {
        let pixel_word = self.mode == InterfaceMode::Parallel16
            && matches!(self.read, Some(Read::Memory { dummy: false, .. }));
        let first = self.read_byte();
        self.data_out = if pixel_word {
            u16::from_be_bytes([first, self.read_byte()])
        } else {
            first.into()
        };
    }

    /// The next byte of the read in progress, or `0` without one.
    fn read_byte(&mut self) -> u8 {
        match self.read {
            Some(Read::Bytes { data, len, pos }) if pos < len => {
                self.read = Some(Read::Bytes {
                    data,
                    len,
                    pos: pos.saturating_add(1),
                });
                data.get(usize::from(pos)).copied().unwrap_or(0)
            }
            Some(Read::Memory {
                dummy: true,
                pixel,
                pos,
            }) => {
                self.read = Some(Read::Memory {
                    dummy: false,
                    pixel,
                    pos,
                });
                0
            }
            Some(Read::Memory {
                dummy: false,
                mut pixel,
                mut pos,
            }) => {
                if pos == 3 {
                    let (column, page) = self.pointer;
                    pixel = self
                        .memory_index(column, page)
                        .and_then(|index| self.gram.get(index))
                        .map_or([0_u8; 3], |pixel| pixel.map(|c| c << 2_u32));
                    self.advance_pointer();
                    pos = 0;
                }
                self.read = Some(Read::Memory {
                    dummy: false,
                    pixel,
                    pos: pos.saturating_add(1),
                });
                pixel.get(usize::from(pos)).copied().unwrap_or(0)
            }
            _ => 0,
        }
    }

    /// Receives a data word for the current command: pixel data after `RAMWR`, else a
    /// parameter. Applies the parameters once all have arrived.
    fn receive_data(&mut self, word: u16) {
        let Some(command) = self.command else {
            return;
        };

        if command == Opcode::RAMWR.code() || command == Opcode::WRITE_MEMORY_CONTINUE.code() {
            match self.mode {
                InterfaceMode::Parallel16 => {
                    let [high, low] = word.to_be_bytes();
                    self.receive_pixel_byte(high);
                    self.receive_pixel_byte(low);
                }
                InterfaceMode::Spi | InterfaceMode::Parallel8 => {
                    self.receive_pixel_byte(low_byte(word));
                }
            }
            return;
        }

        self.store_parameter(command, low_byte(word));
        self.apply_parameters(command);
    }

    /// Appends a parameter byte and records the parameters of `command` so far. Bytes
    /// beyond [`MAX_PARAMETERS`] are dropped.
    fn store_parameter(&mut self, command: u8, byte: u8) {
        let Some(slot) = self.parameters.get_mut(self.parameter_count) else {
            return;
        };

        *slot = byte;
        self.parameter_count = self.parameter_count.saturating_add(1);
        let count = u8::try_from(self.parameter_count).unwrap_or(u8::MAX);
        if let Some(last) = self.last_parameters.get_mut(usize::from(command)) {
            *last = (self.parameters, count);
        }
    }

    /// Applies the parameters of `command` once the last one has arrived.
    fn apply_parameters(&mut self, command: u8) {
        let [p0, p1, p2, p3, p4, p5, ..] = self.parameters;
        let (w0, w2, w4) = (
            u16::from_be_bytes([p0, p1]),
            u16::from_be_bytes([p2, p3]),
            u16::from_be_bytes([p4, p5]),
        );
        match (command, self.parameter_count) {
            (c, 1) if c == Opcode::MADCTL.code() => {
                self.madctl = MemoryAccessControl::from_bits(p0);
            }
            (c, 1) if c == Opcode::COLMOD.code() => self.colmod = p0,
            (c, 4) if c == Opcode::CASET.code() => self.columns = (w0, w2),
            (c, 4) if c == Opcode::PASET.code() => self.pages = (w0, w2),
            (c, 4) if c == Opcode::PTLAR.code() => self.partial_area = (w0, w2),
            (c, 2) if c == Opcode::FRMCTR1.code() => {
                self.frame_control = (p0 & 0x03, p1 & 0x1F);
                self.timing_changes = self.timing_changes.wrapping_add(1);
            }
            (c, 6) if c == Opcode::VSCRDEF.code() => self.scroll_area = (w0, w2, w4),
            (c, 2) if c == Opcode::VSCRSADD.code() && !self.partial_mode => {
                (self.scroll_start, self.scrolling) = (w0, true);
            }
            _ => {}
        }
    }

    /// Collects the bytes of one pixel: two in 16-bit color, three in 18-bit color.
    fn receive_pixel_byte(&mut self, byte: u8) {
        if let Some(slot) = self.pixel_bytes.get_mut(self.pixel_byte_count) {
            *slot = byte;
            self.pixel_byte_count = self.pixel_byte_count.saturating_add(1);
        }

        let sixteen_bit = PixelFormat::from_bits(self.colmod).dbi() == PixelFormat::BPP_16;
        let [b0, b1, b2] = self.pixel_bytes;
        let pixel = match (sixteen_bit, self.pixel_byte_count) {
            (true, 2) => rgb565_to_rgb666(b0, b1),
            (false, 3) => [b0 >> 2_u32, b1 >> 2_u32, b2 >> 2_u32],
            _ => return,
        };
        self.pixel_byte_count = 0;
        self.write_pixel(pixel);
    }

    /// Stores a pixel at the write pointer and advances the pointer.
    fn write_pixel(&mut self, pixel: [u8; 3]) {
        let (column, page) = self.pointer;
        if let Some(slot) = self
            .memory_index(column, page)
            .and_then(|index| self.gram.get_mut(index))
        {
            *slot = pixel;
        }
        self.advance_pointer();
    }

    /// Advances the pointer row by row within the window, wrapping at its end.
    fn advance_pointer(&mut self) {
        let (column, page) = self.pointer;
        self.pointer = if column < self.columns.1 {
            (column.saturating_add(1), page)
        } else if page < self.pages.1 {
            (self.columns.0, page.saturating_add(1))
        } else {
            (self.columns.0, self.pages.0)
        };
    }

    /// Maps a column and page address through `MADCTL` to a frame memory index.
    fn memory_index(&self, column: u16, page: u16) -> Option<usize> {
        let (mut x, mut y) = if self.madctl.row_column_exchange() {
            (page, column)
        } else {
            (column, page)
        };
        if x >= WIDTH || y >= HEIGHT {
            return None;
        }
        if self.madctl.column_address_order() {
            x = LAST_COLUMN.saturating_sub(x);
        }
        if self.madctl.row_address_order() {
            y = LAST_LINE.saturating_sub(y);
        }
        pixel_index(x, y)
    }
}

/// The frame memory index of a memory column and row, or `None` outside the frame
/// memory.
fn pixel_index(column: u16, row: u16) -> Option<usize> {
    if column >= WIDTH || row >= HEIGHT {
        return None;
    }

    usize::from(row)
        .checked_mul(usize::from(WIDTH))?
        .checked_add(usize::from(column))
}

/// Expands a big-endian RGB565 pixel to 6-bit `[r, g, b]`: copies the most significant
/// bit of red and blue into their new least significant bit.
const fn rgb565_to_rgb666(high: u8, low: u8) -> [u8; 3] {
    let r = high >> 3_u32;
    let g = (high & 0x07) << 3_u32 | low >> 5_u32;
    let b = low & 0x1F;
    [r << 1_u32 | r >> 4_u32, g, b << 1_u32 | b >> 4_u32]
}

impl SpiTarget for Ili9341Model {
    fn select(&mut self) {
        self.spi_transactions = self.spi_transactions.wrapping_add(1);
    }

    fn deselect(&mut self) {
        self.spi_end_read();
    }

    fn transfer(&mut self, mosi: u8) -> u8 {
        if self.mode != InterfaceMode::Spi {
            return 0;
        }
        // The chip ignores SDI while it shifts out a response.
        if self.spi_reading() {
            return self.spi_read_byte();
        }
        self.receive(mosi.into(), self.dc);
        0
    }
}

impl Clock for Ili9341Model {
    fn advance_ns(&mut self, ns: u64) {
        self.now_ns = self.now_ns.saturating_add(ns);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::boxed::Box;

    /// A model in 16-bit color.
    fn ready(mode: InterfaceMode) -> Box<Ili9341Model> {
        let mut model = Box::new(Ili9341Model::new(mode));
        model.receive(Opcode::COLMOD.code().into(), false);
        model.receive(0x55, true);
        model
    }

    #[test]
    fn ignores_commands_while_busy() {
        let mut model = Box::new(Ili9341Model::new(InterfaceMode::Spi));
        model.receive(Opcode::SWRESET.code().into(), false);
        model.receive(Opcode::DISPON.code().into(), false);
        assert!(!model.is_display_on());
        assert_eq!(model.ignored_commands(), 1);

        model.advance_ns(BUSY_NS);
        model.receive(Opcode::SLPOUT.code().into(), false);
        assert!(model.is_sleeping(), "SLPOUT needs 120 ms after reset");
        model.receive(Opcode::DISPON.code().into(), false);
        assert!(model.is_display_on());
        assert_eq!(model.ignored_commands(), 2);
    }

    #[test]
    fn writes_window_row_by_row_and_wraps() {
        let mut model = ready(InterfaceMode::Parallel16);
        for (command, parameters) in [
            (Opcode::CASET, [0u8, 1, 0, 2]),
            (Opcode::PASET, [0, 5, 0, 5]),
        ] {
            model.receive(command.code().into(), false);
            for p in parameters {
                model.receive(p.into(), true);
            }
        }
        model.receive(Opcode::RAMWR.code().into(), false);
        for pixel in [0xA, 0xB, 0xC] {
            model.receive(pixel, true);
        }
        assert_eq!((model.gram(1, 5), model.gram(2, 5)), (0xC, 0xB));
    }

    #[test]
    fn panel_shows_memory_bottom_up_and_display_state() {
        let mut model = ready(InterfaceMode::Spi);
        model.receive(Opcode::RAMWR.code().into(), false);
        model.receive(0xF8, true); // Red at memory column 0.
        model.receive(0x00, true);
        let bottom_left = (0, HEIGHT - 1);
        assert_eq!(
            model.panel_pixel(bottom_left.0, bottom_left.1),
            Some([0; 3]),
            "display off"
        );

        model.receive(Opcode::DISPON.code().into(), false);
        model.receive(Opcode::SLPOUT.code().into(), false);
        assert_eq!(
            model.panel_pixel(bottom_left.0, bottom_left.1),
            Some([63, 0, 0])
        );
        assert_eq!(model.panel_pixel(0, 0), Some([0; 3]));
        model.advance_ns(BUSY_NS);
        model.receive(Opcode::INVON.code().into(), false);
        assert_eq!(
            model.panel_pixel(bottom_left.0, bottom_left.1),
            Some([0, 63, 63])
        );
        assert_eq!(model.panel_pixel(WIDTH, 0), None);
    }

    #[test]
    fn spi_pixels_are_big_endian() {
        let mut model = ready(InterfaceMode::Spi);
        model.receive(Opcode::RAMWR.code().into(), false);
        model.receive(0x12, true);
        model.receive(0x34, true);
        assert_eq!(model.gram(0, 0), 0x1234);
    }

    #[test]
    fn madctl_mirrors_and_exchanges() {
        let mut model = ready(InterfaceMode::Spi);
        model.receive(Opcode::MADCTL.code().into(), false);
        model.receive(0xE0, true); // MY | MX | MV
        model.receive(Opcode::CASET.code().into(), false);
        for p in [0u8, 10, 0, 10] {
            model.receive(p.into(), true);
        }
        model.receive(Opcode::PASET.code().into(), false);
        for p in [0u8, 3, 0, 3] {
            model.receive(p.into(), true);
        }
        model.receive(Opcode::RAMWR.code().into(), false);
        model.receive(0xFF, true);
        model.receive(0xFF, true);
        // Exchange: memory x = page 3, y = column 10; then mirrored.
        assert_eq!(model.gram(WIDTH - 1 - 3, HEIGHT - 1 - 10), 0xFFFF);
    }
}
