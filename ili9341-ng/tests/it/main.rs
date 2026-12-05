//! Integration tests of the driver against the behavioral model in `ili9341-sim`.
//!
//! The modules are `cfg(test)` so that clippy treats their helpers as test code, as
//! `clippy.toml` allows for tests.

#[cfg(test)]
mod driver;
#[cfg(test)]
mod properties;
