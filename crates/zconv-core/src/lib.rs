pub mod control;
pub mod conversion;
pub mod encoders;
pub mod files;

// Get package version
pub fn get_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
pub mod batch;
pub mod encoding;
pub mod hardware;
pub mod output;
pub mod process;
