//! Read commands and their responses.
//!
//! Each query is a unit struct implementing [`hardware_commands::Query`]: its opcode, the
//! length of its response and the type it decodes into. Dummy cycles are framing and stay
//! in the driver.

use hardware_commands::FromBits;

use crate::{ImageMode, MemoryAccessControl, PixelFormat, PowerMode, SelfDiagnostic, SignalMode};

/// Defines a parameterless query: a unit struct, its opcode and its response.
macro_rules! query {
    ($(#[$doc:meta])* $name:ident = $command:ident -> [u8; $n:literal] => $response:ty) => {
        $(#[$doc])*
        #[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub struct $name;

        impl hardware_commands::Command for $name {
            type Opcode = u8;
            const OPCODE: u8 = crate::Opcode::$command.code();
        }

        impl hardware_commands::Query for $name {
            type Raw = [u8; $n];
            type Response = $response;
        }
    };
}

/// Response of [`RDDST`](crate::Opcode::RDDST) (09h): the 32-bit display status, with the
/// datasheet's layout: booster, `MADCTL`, pixel format, idle, partial, sleep, normal and
/// scroll mode, inversion, display on, and the tearing effect.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DisplayStatus(pub u32);

impl FromBits<[u8; 4]> for DisplayStatus {
    fn from_bits_ref(value: &[u8; 4]) -> Self {
        Self(u32::from_be_bytes(*value))
    }
}

/// Response of [`RDDIDIF`](crate::Opcode::RDDIDIF) (04h): manufacturer ID, module or
/// driver version, and module or driver ID. The values depend on the module.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DisplayId(pub [u8; 3]);

impl FromBits<[u8; 3]> for DisplayId {
    fn from_bits_ref(value: &[u8; 3]) -> Self {
        Self(*value)
    }
}

/// Response of [`RDID1`](crate::Opcode::RDID1)–[`RDID3`](crate::Opcode::RDID3): one byte
/// of the display identification.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct IdByte(pub u8);

impl FromBits<[u8; 1]> for IdByte {
    fn from_bits_ref(value: &[u8; 1]) -> Self {
        let [byte] = *value;
        Self(byte)
    }
}

/// Response of [`GET_SCANLINE`](crate::Opcode::GET_SCANLINE) (45h): the scanline the
/// panel refresh is at, 10 bits.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Scanline(pub u16);

impl FromBits<[u8; 2]> for Scanline {
    fn from_bits_ref(value: &[u8; 2]) -> Self {
        // `GTS[9:0]`: the upper bits of the first byte are unused.
        Self(u16::from_be_bytes(*value) & 0x3FF)
    }
}

query!(
    /// `RDDIDIF` (04h): reads the display identification.
    ReadDisplayId = RDDIDIF -> [u8; 3] => DisplayId
);
query!(
    /// `RDDST` (09h): reads the display status.
    ReadDisplayStatus = RDDST -> [u8; 4] => DisplayStatus
);
query!(
    /// `RDDPM` (0Ah): reads the display power mode.
    ReadPowerMode = RDDPM -> [u8; 1] => PowerMode
);
query!(
    /// `RDDMADCTL` (0Bh): reads the memory access control.
    ReadMemoryAccessControl = RDDMADCTL -> [u8; 1] => MemoryAccessControl
);
query!(
    /// `RDDCOLMOD` (0Ch): reads the pixel format.
    ReadPixelFormat = RDDCOLMOD -> [u8; 1] => PixelFormat
);
query!(
    /// `RDDIM` (0Dh): reads the display image mode.
    ReadImageMode = RDDIM -> [u8; 1] => ImageMode
);
query!(
    /// `RDDSM` (0Eh): reads the display signal mode.
    ReadSignalMode = RDDSM -> [u8; 1] => SignalMode
);
query!(
    /// `RDDSDR` (0Fh): reads the self-diagnostic result.
    ReadSelfDiagnostic = RDDSDR -> [u8; 1] => SelfDiagnostic
);
query!(
    /// `GET_SCANLINE` (45h): reads the scanline the panel refresh is at.
    GetScanline = GET_SCANLINE -> [u8; 2] => Scanline
);
query!(
    /// `RDID1` (DAh): reads the manufacturer ID.
    ReadId1 = RDID1 -> [u8; 1] => IdByte
);
query!(
    /// `RDID2` (DBh): reads the module or driver version.
    ReadId2 = RDID2 -> [u8; 1] => IdByte
);
query!(
    /// `RDID3` (DCh): reads the module or driver ID.
    ReadId3 = RDID3 -> [u8; 1] => IdByte
);

#[cfg(test)]
mod tests {
    use hardware_commands::{Command as _, Query};

    use super::*;

    #[test]
    fn queries_decode_their_responses() {
        assert_eq!(ReadMemoryAccessControl::OPCODE, 0x0B, "RDDMADCTL opcode");
        assert_eq!(
            ReadMemoryAccessControl::decode(&[0x48]),
            Ok(MemoryAccessControl::from_bits(0x48)),
            "RDDMADCTL response"
        );
        assert_eq!(
            ReadDisplayStatus::decode(&[0x80, 0x00, 0x00, 0x01]),
            Ok(DisplayStatus(0x8000_0001)),
            "RDDST is big-endian"
        );
        assert_eq!(
            GetScanline::decode(&[0xFD, 0x02]),
            Ok(Scanline(0x102)),
            "GTS is 10 bits"
        );
        assert_eq!(ReadId3::OPCODE, 0xDC, "RDID3 opcode");
    }
}
