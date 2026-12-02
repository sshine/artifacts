//! Types both halves of artifact share: the names an artifact goes by, and the shapes
//! the API speaks.
//!
//! The server and the CLI are released as separate artifacts with no compiler
//! between them, so the request and response types live here rather than in the
//! server, and a renamed field is a compile error rather than a 400.

mod api;
mod model;
mod names;

pub use api::*;
pub use model::*;
pub use names::*;
