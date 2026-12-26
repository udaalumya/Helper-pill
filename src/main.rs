#![windows_subsystem = "windows"]

mod pill_logic;
mod window;

fn main() {
    if let Err(err) = window::run() {
        let _ = err;
    }
}
