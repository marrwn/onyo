//! UI-free core of the study timer app.
//!
//! Rule: nothing in this crate may import GPUI or touch the network.
//! That keeps it unit-testable now and reusable by "room mode" later.

pub mod timer;

pub use timer::{format_mm_ss, Config, Phase, PhaseEnd, Timer};
