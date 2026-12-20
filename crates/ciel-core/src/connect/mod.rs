//! Ciel Connect: a phone and this computer on the same network, one playing and the
//! other its remote, as 2.x and the phone do it (`shared/src/connect/protocol.ts`).

pub mod crypto;
pub mod discovery;
pub mod link;
pub mod lyrics;
pub mod protocol;

#[cfg(test)]
mod tests;
