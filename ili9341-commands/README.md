# Ilitek ILI9341 TFT LCD Controller Commands

[![Crates.io][crates-image]][crates-link]
[![Docs][docs-image]][docs-link]
[![Build Status][build-image]][build-link]
[![Safety Dance][safety-image]][safety-link]
![MSRV][msrv-image]
[![EUPL 1.2 licensed][license-eupl-image]][license-eupl-link]
[![Apache 2.0 licensed][license-apache-image]][license-apache-link]
[![MIT licensed][license-mit-image]][license-mit-link]

> A typed map of the ILI9341's command set.

Formerly [`ili9341-registers`](https://crates.io/crates/ili9341-registers).

The ILI9341 has no addressable registers: the host sends a command byte with `D/CX` low,
followed by its parameters with `D/CX` high. This crate provides the command codes
(`Opcode`), the bit layouts of flag parameters (`MemoryAccessControl` for `MADCTL`,
`PixelFormat` for `COLMOD`) and the `CASET`/`PASET` encoding (`address_range`).

The parameter types are typed commands of [`hardware-commands`]: each knows its opcode and
encodes its parameter bytes. The read commands (`RDDST`, `RDDMADCTL`, `RDDIDIF`, ...) are
queries that decode their response:

```rust
use ili9341_commands::hardware_commands::{Command as _, Query, ToBits};
use ili9341_commands::{ColumnAddressSet, ReadMemoryAccessControl};

// CASET (2Ah): columns 0 to 239, big-endian.
let window = ColumnAddressSet { start: 0, end: 239 };
assert_eq!(ColumnAddressSet::OPCODE, 0x2A);
assert_eq!(window.to_bits(), [0x00, 0x00, 0x00, 0xEF]);

// RDDMADCTL (0Bh) answers with the MADCTL value.
let Ok(madctl) = ReadMemoryAccessControl::decode(&[0x48]);
assert!(madctl.column_address_order() && madctl.bgr());
```

Codes and layouts follow the ILI9341 datasheet (V1.11).

[`hardware-commands`]: https://crates.io/crates/hardware-commands

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2, ([LICENSE-EUPL](https://github.com/sunsided/ili9341/blob/main/LICENSE-EUPL)
  or https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12)
- Apache License, Version 2.0, ([LICENSE-APACHE](https://github.com/sunsided/ili9341/blob/main/LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](https://github.com/sunsided/ili9341/blob/main/LICENSE-MIT) or http://opensource.org/licenses/MIT)

[crates-image]: https://img.shields.io/crates/v/ili9341-commands
[crates-link]: https://crates.io/crates/ili9341-commands
[docs-image]: https://docs.rs/ili9341-commands/badge.svg
[docs-link]: https://docs.rs/ili9341-commands/
[build-image]: https://github.com/sunsided/ili9341/actions/workflows/ci.yml/badge.svg
[build-link]: https://github.com/sunsided/ili9341/actions/workflows/ci.yml
[safety-image]: https://img.shields.io/badge/unsafe-forbidden-success.svg
[safety-link]: https://github.com/rust-secure-code/safety-dance/
[msrv-image]: https://img.shields.io/badge/rustc-1.85+-blue.svg
[license-eupl-image]: https://img.shields.io/badge/license-EUPL_1.2-blue.svg
[license-eupl-link]: https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12
[license-apache-image]: https://img.shields.io/badge/license-Apache_2.0-blue.svg
[license-apache-link]: https://www.apache.org/licenses/LICENSE-2.0
[license-mit-image]: https://img.shields.io/badge/license-MIT-blue.svg
[license-mit-link]: https://opensource.org/licenses/MIT
