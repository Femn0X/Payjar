//! Payjar's shared language runtime and initial embedding API.
//!
//! The low-level legacy module is exposed to keep the CLI on the same implementation.
//! Use [Payjar] for restricted embedded execution. Neither API is a sandbox for
//! hostile code: cooperative limits do not provide full memory isolation or portable Result-based propagation.

pub mod payjar;
pub use payjar::sdk::{ExecutionResult, HostPackages, Payjar, PayjarConfig, PayjarError, PayjarErrorKind};
