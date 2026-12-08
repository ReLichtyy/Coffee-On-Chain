//! Goals: funding goals held in Trustless Work single-release escrows
//! (docs/decisiones/0011).
//!
//! Contributions go to the goal's escrow, never to the CoffeeOnChain contract
//! or to this backend. People sign their own transactions in the browser
//! (deploy and completion by the creator, funding by contributors); the
//! backend only signs as the platform (approve, release, dispute, resolve).
//! Needs `TW_API_KEY`, `PLATFORM_SECRET` and `DISPUTE_RESOLVER_SECRET`;
//! without them the write endpoints answer 503 and reads still work.

pub mod chain;
pub mod escrow;
pub mod model;
pub mod repository;
pub mod routes;
pub mod service;
pub mod trustless;
pub mod verify;
pub mod worker;
