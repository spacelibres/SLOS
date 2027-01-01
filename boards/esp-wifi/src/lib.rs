//! SLOS GP Ethernet adapter for the Espressif Wi-Fi/PHY stack.
//! Acquire a single interface after controller initialization. Its lifetime
//! is bounded by a controller borrow so shutdown cannot race an I/O poll.
#![no_std]
#![forbid(unsafe_code)]
#[cfg(all(feature = "ap", feature = "sta"))]
compile_error!("select one ESP target");
#[cfg(target_os = "none")]
mod port;
#[cfg(target_os = "none")]
pub use port::*;
pub use slos_gp::radio::{Error, Ethernet};
