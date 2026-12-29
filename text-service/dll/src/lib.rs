//! The text service: the DLL that Windows loads into every application.

// The name of the crate is the name of the DLL, inside the file as well.
#![allow(non_snake_case)]

pub mod apartment;
pub mod guard;
