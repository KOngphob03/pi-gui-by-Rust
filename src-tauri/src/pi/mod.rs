mod discovery;
mod process;
pub mod protocol;

pub use discovery::{Engine, EngineInfo, discover};
pub use process::{Client, ExitGuard};
