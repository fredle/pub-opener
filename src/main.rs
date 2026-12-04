//! PUB Opener - Open .pub Files & Convert to PDF - Open Publisher (.pub) files without Publisher and save them as PDF or pictures.
//!
//!   pub_opener.exe                 open the app
//!   pub_opener.exe --auto-update   internal: background update check/download
//!   pub_opener.exe <file.pub>      open a file (Explorer's "Open with")
//!   pub_opener.exe --shots <dir>   write screenshots of made-up scenes, then exit
//!                                 (add --theme dark for the dark look)
//!   pub_opener.exe --register-shell | --unregister-shell   "Open with" entry

#![windows_subsystem = "windows"]

mod app;
mod clipboard;
mod export;
mod fonts;
mod i18n;
mod pictures;
mod pubdoc;
mod renderer;
mod scenes;
mod textlayout;
mod feedback;
mod license;
mod shell;
mod settings;
mod shots;
mod theme;
mod update;

fn main() {
    // First thing, always: Velopack may need to run an install/uninstall/
    // update hook and exit before any of our own argument handling runs.
    update::run_app_hooks();

    let args: Vec<String> = std::env::args().skip(1).collect();

    // The detached child spawned below; must not spawn another.
    if args.first().map(String::as_str) == Some("--auto-update") {
        update::run_background_update();
        return;
    }
    // Manual (re)registration of "Open with"; the Velopack hooks normally do
    // this.
    match args.first().map(String::as_str) {
        Some("--register-shell") => {
            if let Err(e) = shell::register() {
                eprintln!("{e}");
            }
            return;
        }
        Some("--unregister-shell") => {
            shell::unregister();
            return;
        }
        _ => {}
    }
    if !args.iter().any(|a| a == "--shots") {
        update::maybe_spawn_background_update();
    }

    if let Err(e) = app::run(args) {
        eprintln!("{e}");
    }
}
