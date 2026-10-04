// No console window in release builds: ASTRA's UI is the Bubble and the tray.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    astra_app::run();
}
