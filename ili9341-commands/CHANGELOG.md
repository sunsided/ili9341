# Changelog

All notable changes to this project will be documented in this file.
This project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]


## [0.3.1](https://github.com/sunsided/ili9341/compare/ili9341-commands-v0.3.0...ili9341-commands-v0.3.1) - 2026-12-05

Renamed from `ili9341-registers`; the history below is the history of `ili9341-registers`.

### Added

- Adopt `hardware-commands`: `MemoryAccessControl` and `PixelFormat` implement
  `hardware_commands::Command` (opcode `MADCTL` / `COLMOD`) and `ToBits` / `FromBits` on
  their parameter byte. The crate re-exports `hardware_commands`.
- Typed commands with parameters: `ColumnAddressSet`, `PageAddressSet`, `PartialArea`,
  `VerticalScrollingDefinition`, `VerticalScrollingStart`, `TearScanline`,
  `TearingEffectOn` and `FrameRateControl`.
- Queries (`hardware_commands::Query`) for the documented read commands: `ReadDisplayId`,
  `ReadDisplayStatus`, `ReadPowerMode`, `ReadMemoryAccessControl`, `ReadPixelFormat`,
  `ReadImageMode`, `ReadSignalMode`, `ReadSelfDiagnostic`, `GetScanline` and
  `ReadId1`–`ReadId3`, with the responses `DisplayId`, `DisplayStatus`, `ImageMode`,
  `SignalMode`, `SelfDiagnostic`, `Scanline` and `IdByte`.
- Kani proofs of the parameter encodings.

### Changed

- [**breaking**] Rename the crate from `ili9341-registers` to `ili9341-commands` (Rust path
  `ili9341_commands`): the ILI9341 has commands, not registers.
- [**breaking**] Rename the opcode enum `Command` to `Opcode`, so it no longer shares its
  name with the `hardware_commands::Command` trait. `Command::SWRESET` becomes
  `Opcode::SWRESET`; the variants and `code()` are unchanged.
- New dependency: `hardware-commands` 0.1.
- `Opcode::code`, `address_range` and `PixelFormat::rgb565` are `#[must_use]`.
- Enable the safety-critical lint set of the workspace and fix its findings.
- Switch releases from cargo-release to release-plz.

## [0.3.0] - 2026-11-16

[0.3.0]: https://github.com/sunsided/ili9341/releases/tag/v0.3.0

### Changed

- No changes; the version follows `ili9341-ng`.

## [0.2.0] - 2026-11-15

[0.2.0]: https://github.com/sunsided/ili9341/releases/tag/v0.2.0

### Added

- `PowerMode`, the response of `RDDPM`.
- The commands `RDDIM`, `RDDSM` and `RDDSDR`.

## [0.1.0] - 2026-11-15

[0.1.0]: https://github.com/sunsided/ili9341/releases/tag/v0.1.0

### Added

- Command codes, `MADCTL` and `COLMOD` parameter layouts, `CASET`/`PASET` encoding.
