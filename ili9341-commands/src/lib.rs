//! # Ilitek ILI9341 TFT LCD Controller Commands
//!
//! This crate provides the ILI9341 command set and typed parameter layouts.
//!
//! The ILI9341 has no addressable register file: the host sends a command byte with the
//! `D/CX` line low, followed by its parameter bytes with `D/CX` high. [`Opcode`] lists the
//! command codes; the parameter types in this crate encode the bit layouts of the
//! parameters and responses that carry flags.
//!
//! Parameter types implement [`hardware_commands::Command`] and
//! [`ToBits`](hardware_commands::ToBits), read commands implement
//! [`hardware_commands::Query`], so a driver sends and reads all of them through one generic
//! path. Commands without parameters are only in [`Opcode`].
//!
//! Command codes and bit layouts follow the ILI9341 datasheet (V1.11).

#![deny(missing_docs)]
#![no_std]
#![forbid(unsafe_code)]
// Enables the `doc_cfg` feature when the `docsrs` configuration attribute is defined.
#![cfg_attr(docsrs, feature(doc_cfg))]

mod commands;
mod parameters;
mod queries;
#[cfg(kani)]
mod verification;

/// Doctests for the code examples in README.md (not part of the API).
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme_doctests {}

pub use commands::*;
pub use hardware_commands;
pub use parameters::*;
pub use queries::*;

/// The number of columns of the frame memory (the short side of the panel).
pub const WIDTH: u16 = 240;

/// The number of rows of the frame memory (the long side of the panel).
pub const HEIGHT: u16 = 320;
