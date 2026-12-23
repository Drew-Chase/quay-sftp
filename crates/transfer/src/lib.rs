//! The transfer queue. It copies files and folders over connections of its own, so browsing stays quick.

mod item;
mod meter;
mod name;
mod queue;
mod work;

pub use item::{Choice, Direction, State, Transfer, TransferId};
pub use name::local_name;
pub use queue::{Connector, Queue};
