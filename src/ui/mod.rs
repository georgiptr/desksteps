//! Native Windows presentation. Domain and application code do not call this layer.
pub(crate) mod actions;
pub(crate) mod compact;
pub(crate) mod console;
pub(crate) mod dialogs;
pub(crate) mod kit;
pub(crate) mod main_window;
pub(crate) mod model;
pub(crate) mod native;
pub(crate) mod simulator;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod tray;
