//! Throwaway spike for Step 3. Physical entity and a hand-written logical `Vessel`.
//!
//! Application code should only need [`logical`]. [`physical`] and [`write`] are the
//! hand-written stand-ins for what the generators and the runtime will do.
pub mod logical;
pub mod physical;
pub mod write;
