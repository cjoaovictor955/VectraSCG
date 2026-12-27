mod app;
mod bridge;
mod commands;
mod device;
mod files;
mod input;
#[cfg(all(test, windows))]
mod input_smoke;
mod native;
mod network;
mod phones;
mod process;
#[cfg(test)]
mod test_support;
mod tool_install;
mod tool_integrity;
mod video;
mod view;

mod automation;
pub mod desktop;
mod developer;
mod mcp;
pub mod setup;
pub mod supervisor;

mod fs_support;
mod image_io;

mod ai;
