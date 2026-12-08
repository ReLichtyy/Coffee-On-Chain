//! Domain modules of the monolith. Each one owns its tables, repository,
//! service and routes. Dependency direction: creators -> tips (never back).

pub mod creators;
pub mod goals;
pub mod rewards;
pub mod tips;
