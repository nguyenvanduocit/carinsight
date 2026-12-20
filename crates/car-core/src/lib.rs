//! Pure logic about the owner's car: requests, reply parsing, decoding, CSV rows, summaries, trip state and the
//! upload formats. No I/O, so the iPhone app, the Cloudflare Worker and the Mac tools share it.
#![forbid(unsafe_code)]
pub mod adapter;
pub mod catalog;
pub mod elm;
pub mod idle;
pub mod layout;
pub mod live;
pub mod profile;
pub mod queue;
pub mod row;
pub mod studio;
pub mod summary;
pub mod trip;
pub mod vehicle;
pub mod wire;
pub mod draw;
pub mod presets;
