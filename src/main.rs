mod player;
mod tracks;
mod ui;

use gtk4::prelude::*;
use gtk4::{Application, glib};

const APP_ID: &str = "eu.dkvz.GtkMidiPlayer";

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
        } else {
            ui::build_ui(app);
        }
    });

    app.run()
}
