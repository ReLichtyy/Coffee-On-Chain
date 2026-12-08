//! Rewards: supporter credentials issued with ACTA (docs/decisiones/0012).
//!
//! A wallet that gave a creator enough tips (the creator's threshold, from
//! `modules::creators::rewards`) claims a "Supporter" credential; the
//! platform's ACTA issuer account sponsors the wallet's vault and issues it.
//! The credential unlocks the creator's exclusive text and link, served off
//! chain to the wallet that signs the access message. Needs `ACTA_API_KEY`,
//! `ACTA_ISSUER_SECRET` and `ACTA_ISSUER_DID`; without them claiming answers
//! 503 and the reads (and the exclusive content) still work.
//!
//! Depends on creators (handle, threshold, exclusive content) and tips (tips
//! given), never the other way around.

pub mod acta;
pub mod chain;
pub mod model;
pub mod repository;
pub mod routes;
pub mod service;
pub mod verify;
