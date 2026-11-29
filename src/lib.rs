//! Payjar's shared language runtime and initial embedding API.
//!
//! The low-level legacy module is exposed to keep the CLI on the same implementation.
//! Use [Payjar] for restricted embedded execution. Neither API is a sandbox for
//! hostile code: resource limits and portable error propagation are not implemented.

pub mod payjar;
pub use payjar::sdk::{ExecutionResult, HostPackages, Payjar, PayjarConfig, PayjarError, PayjarErrorKind};
