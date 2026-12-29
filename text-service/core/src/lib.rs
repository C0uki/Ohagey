//! The parts of the text service that need neither Windows nor TSF, so that
//! they can be tested anywhere.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod candidates;
pub mod keys;
pub mod protocol;
pub mod romaji;
pub mod symbols;
pub mod wire;
