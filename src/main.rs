#![windows_subsystem = "windows"]

mod eject_check;
mod pill_logic;
mod recent_files;
mod settings;
mod settings_ui_logic;
mod settings_window;
mod shell_ops;
mod slow_pc;
mod tidy_up;
mod window;

fn main() {
    let Some(_instance_guard) = shell_ops::acquire_single_instance() else {
        return;
    };
    if let Err(err) = window::run() {
        let _ = err;
    }
}
