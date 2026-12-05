# Ilitek ILI9341 TFT LCD Controller

[![CI](https://github.com/sunsided/ili9341/actions/workflows/ci.yml/badge.svg)](https://github.com/sunsided/ili9341/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/sunsided/ili9341/graph/badge.svg)](https://codecov.io/gh/sunsided/ili9341)

> Platform-agnostic Rust support for the Ilitek ILI9341 240×320 TFT LCD controller.

![The ESP32-C3 example on Wokwi's ILI9341: color bars, a circle and text](https://raw.githubusercontent.com/sunsided/ili9341/main/docs/screenshot.png)

*The [ESP32-C3 example](https://github.com/sunsided/ili9341/tree/main/examples/esp32c3) in Wokwi, landscape orientation.*

| Crate                                        | Description                                                        |
|----------------------------------------------|--------------------------------------------------------------------|
| [`ili9341-commands`](https://github.com/sunsided/ili9341/tree/main/ili9341-commands)     | The ILI9341 command set and parameter layouts.                     |
| [`ili9341-ng`](https://github.com/sunsided/ili9341/tree/main/ili9341-ng)                   | An `embedded-hal` 1.0 driver (blocking and async, SPI and parallel). |
| [`ili9341-sim`](https://github.com/sunsided/ili9341/tree/main/ili9341-sim)                 | A behavioral model of the controller for tests.                    |

## Emulation

The behavioral model in `ili9341-sim` decodes the command stream of the SPI and parallel
interfaces into a frame memory, and enforces the datasheet's reset and sleep timing.
It is used both in host tests of the driver and as a [Wokwi](https://wokwi.com) custom
chip ([`sim/wokwi-chip`](https://github.com/sunsided/ili9341/blob/main/sim/wokwi-chip/README.md)). Unlike Wokwi's built-in ILI9341
part, the chip answers SPI reads and supports the parallel buses, 18-bit color,
scrolling and partial mode.

The example firmware in [`examples/esp32c3`](https://github.com/sunsided/ili9341/blob/main/examples/esp32c3/README.md) runs against
both, using `wokwi-cli`: the drawing scenario on the built-in part and on the chip,
read-back scenarios over SPI (with `TE` timing) and the parallel bus on the chip, and the
async driver flushing a framebuffer over DMA. Every [GitHub Release](https://github.com/sunsided/ili9341/releases)
carries the chip as `chip.zip`, for use with a `github:` dependency in `diagram.json`.

For the [Wokwi](https://wokwi.com) web editor, which no longer compiles Rust,
[`examples/arduino-esp32c3`](https://github.com/sunsided/ili9341/blob/main/examples/arduino-esp32c3/README.md) draws the same picture
from an Arduino sketch with raw ILI9341 commands, on the built-in part or on the chip.

**[Try it in the browser](https://wokwi.com/projects/480785747677505537)**: an ESP32-C3 drawing on the emulated ILI9341 chip on
wokwi.com, and reading its display ID back.

## Development

The [Taskfile](https://github.com/sunsided/ili9341/blob/main/Taskfile.dist.yaml) wraps the
common commands: `task ci` runs what CI runs, `task test` the tests, `task lint` the
linters, `task examples` builds the Wokwi chip and the ESP32-C3 firmware, and
`task wokwi:sim` runs its scenarios. `task` lists everything.
[CONTRIBUTING.md](https://github.com/sunsided/ili9341/blob/main/CONTRIBUTING.md) describes
the setup, the code style and the branch and commit rules.

## Releasing

[release-plz](https://release-plz.dev/) keeps a release PR up to date on `main`. Both
published crates share one version. A merge of the release PR tags `ili9341-ng` as `vX.Y.Z`
and `ili9341-commands` as `ili9341-commands-vX.Y.Z` and creates their GitHub Releases. Each
tag runs the publish workflow, which publishes its crate to crates.io via
[trusted publishing](https://crates.io/docs/trusted-publishing) (no API token in the
repository), and attaches the packaged `.crate` files (and, for `vX.Y.Z`, the Wokwi chip
`chip.zip`),
with [build provenance attestations](https://docs.github.com/actions/security-for-github-actions/using-artifact-attestations),
to the GitHub Release.

## Code of Conduct

We abide by the [Contributor Covenant][cc] and ask that you do as well.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2, ([LICENSE-EUPL](https://github.com/sunsided/ili9341/blob/main/LICENSE-EUPL)
  or https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12)
- Apache License, Version 2.0, ([LICENSE-APACHE](https://github.com/sunsided/ili9341/blob/main/LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](https://github.com/sunsided/ili9341/blob/main/LICENSE-MIT) or http://opensource.org/licenses/MIT)

[cc]: https://contributor-covenant.org
