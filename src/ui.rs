use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, SelectionMode, glib,
};

use crate::player::{self, Player};
use crate::tracks::{scan_tracks, track_name};

pub(crate) fn build_ui(app: &Application) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let tracks = Rc::new(scan_tracks(&cwd));
    let soundfont = player::soundfont_path();
    let player = Rc::new(RefCell::new(Player::new(soundfont.clone())));

    let initial_status = if tracks.is_empty() {
        format!("No .mid or .midi files found in {}.", cwd.display())
    } else if !soundfont.is_file() {
        format!(
            "SoundFont not found at {}. Set FLUIDSYNTH_SOUNDFONT to a valid .sf2 file.",
            soundfont.display()
        )
    } else {
        format!("{} track(s) found. Click a track to play it.", tracks.len())
    };

    let head_label = Label::builder()
        .label(format!("Current dir.: {}", cwd.display().to_string()))
        .xalign(0.0)
        .wrap(true)
        .build();
    // title.add_css_class("title-1");

    let list = ListBox::builder()
        .selection_mode(SelectionMode::Single)
        .activate_on_single_click(true)
        .build();

    for track in tracks.iter() {
        let row = ListBoxRow::new();
        let label = Label::builder()
            .label(track_name(track))
            .xalign(0.0)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(8)
            .margin_end(8)
            .build();

        row.set_child(Some(&label));
        list.append(&row);
    }

    let scrolled = ScrolledWindow::builder()
        .vexpand(true)
        .min_content_height(240)
        .has_frame(true)
        .child(&list)
        .build();

    let status = Label::builder()
        .label(&initial_status)
        .xalign(0.0)
        .wrap(true)
        .build();

    let stop_button = Button::with_label("Stop");
    let resume_button = Button::with_label("Resume");
    let quit_button = Button::with_label("Quit");

    stop_button.set_sensitive(false);
    resume_button.set_sensitive(false);

    let controls = GtkBox::new(Orientation::Horizontal, 8);
    controls.append(&stop_button);
    controls.append(&resume_button);

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    controls.append(&spacer);
    controls.append(&quit_button);

    let root = GtkBox::new(Orientation::Vertical, 12);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);
    root.append(&head_label);
    root.append(&scrolled);
    root.append(&status);
    root.append(&controls);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Current dir MIDI Player")
        .default_width(600)
        .default_height(620)
        .child(&root)
        .build();

    list.connect_row_activated({
        let tracks = Rc::clone(&tracks);
        let player = Rc::clone(&player);
        let status = status.clone();
        let stop_button = stop_button.clone();
        let resume_button = resume_button.clone();

        move |_, row| {
            let index = row.index();
            if index < 0 {
                return;
            }

            let Some(track) = tracks.get(index as usize) else {
                return;
            };

            play_track(track, &player, &status, &stop_button, &resume_button);
        }
    });

    stop_button.connect_clicked({
        let player = Rc::clone(&player);
        let status = status.clone();
        let stop_button = stop_button.clone();
        let resume_button = resume_button.clone();

        move |_| {
            let (result, name) = {
                let mut playback = player.borrow_mut();
                let result = playback.pause();
                (result, playback.current_track_name())
            };

            match result {
                Ok(()) => {
                    status.remove_css_class("error");
                    status.set_text(&format!(
                        "Paused: {}",
                        name.unwrap_or_else(|| "unknown track".to_string())
                    ));
                }
                Err(error) => show_error(&status, &error),
            }

            sync_controls(&player, &stop_button, &resume_button);
        }
    });

    resume_button.connect_clicked({
        let player = Rc::clone(&player);
        let status = status.clone();
        let stop_button = stop_button.clone();
        let resume_button = resume_button.clone();

        move |_| {
            let (result, name) = {
                let mut playback = player.borrow_mut();
                let result = playback.resume();
                (result, playback.current_track_name())
            };

            match result {
                Ok(()) => {
                    status.remove_css_class("error");
                    status.set_text(&format!(
                        "Playing: {}",
                        name.unwrap_or_else(|| "unknown track".to_string())
                    ));
                }
                Err(error) => show_error(&status, &error),
            }

            sync_controls(&player, &stop_button, &resume_button);
        }
    });

    quit_button.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });

    window.connect_close_request({
        let player = Rc::clone(&player);
        move |_| {
            player.borrow_mut().terminate();
            glib::Propagation::Proceed
        }
    });

    app.connect_shutdown({
        let player = Rc::clone(&player);
        move |_| player.borrow_mut().terminate()
    });

    glib::timeout_add_local(Duration::from_millis(500), {
        let player = Rc::clone(&player);
        let status = status.clone();
        let stop_button = stop_button.clone();
        let resume_button = resume_button.clone();

        move || {
            let finished = {
                let mut playback = player.borrow_mut();
                if playback.poll_finished() {
                    playback.current_track_name()
                } else {
                    None
                }
            };

            if let Some(name) = finished {
                status.remove_css_class("error");
                status.set_text(&format!("Finished: {name}"));
                sync_controls(&player, &stop_button, &resume_button);
            }

            glib::ControlFlow::Continue
        }
    });

    window.present();
}

fn play_track(
    track: &Path,
    player: &Rc<RefCell<Player>>,
    status: &Label,
    stop_button: &Button,
    resume_button: &Button,
) {
    let result = { player.borrow_mut().play(track) };

    match result {
        Ok(()) => {
            status.remove_css_class("error");
            status.set_text(&format!("Playing: {}", track_name(track)));
        }
        Err(error) => show_error(status, &error),
    }

    sync_controls(player, stop_button, resume_button);
}

fn sync_controls(player: &Rc<RefCell<Player>>, stop_button: &Button, resume_button: &Button) {
    let playback = player.borrow();
    stop_button.set_sensitive(playback.is_playing());
    resume_button.set_sensitive(playback.is_paused());
}

fn show_error(status: &Label, message: &str) {
    status.add_css_class("error");
    status.set_text(message);
}
