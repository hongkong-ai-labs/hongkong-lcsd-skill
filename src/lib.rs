//! Hong Kong Leisure and Cultural Services Department data, as a library.
//!
//! The crate splits in three:
//!
//! - [`model`] and [`parse`] are pure: they turn the bytes LCSD publishes into
//!   typed records and never touch the network, so the test suite runs offline.
//! - [`api`] is the only module that fetches.
//! - [`queries`], [`render`] and [`mcp`] sit on top of both.

pub mod api;
pub mod catalogue;
pub mod lang;
pub mod mcp;
pub mod model;
pub mod parse;
pub mod queries;
pub mod render;
