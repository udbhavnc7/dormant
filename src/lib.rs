pub mod adapters;
#[cfg(target_os = "linux")]
pub mod fs_guard;
#[cfg(windows)]
#[path = "fs_guard_windows.rs"]
pub mod fs_guard;
pub mod git;
pub mod lifecycle;
pub mod model;
pub mod npm;
pub mod scan;
pub mod scenes;
pub mod store;
pub mod ui;

pub use model::*;

pub mod onboarding;
