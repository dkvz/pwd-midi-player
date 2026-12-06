use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Adjustment, Application, ApplicationWindow, Box as GtkBox, Button, ComboBoxText, Label, ListBox,
    ListBoxRow, Orientation, Scale, ScrolledWindow, SelectionMode, glib,
};

use crate::player::{self, Player};
use crate::tracks::{scan_tracks, track_name};

pub(crate) fn build_ui(app: &Application) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let tracks = Rc::new(scan_tracks(&cwd));
    let soundfont_dir = player::soundfont_dir();
    let soundfonts = Rc::new(player::scan_soundfonts(&soundfont_dir));
    let default_soundfont = player::default_soundfont_path(&soundfonts);
    let player = Rc::new(RefCell::new(Player::new(default_soundfont.clone())));

    let initial_status = if tracks.is_empty() {
        format!("No .mid or .midi files found in {}.", cwd.display())
    } else if soundfonts.is_empty() {
        format!("No .sf2 files found in {}.", soundfont_dir.display())
    } else if let Some(soundfont) = default_soundfont.as_ref() {
        format!(
            "{} track(s) found. Using {}. Click a track to play it.",
            tracks.len(),
            player::soundfont_name(soundfont)
        )
    } else {
        format!("{} track(s) found. Select a SoundFont to play them.", tracks.len())
    };

    let head_label = Label::builder()
        .label(format!("Current dir.: {}", cwd.display().to_string()))
        .xalign(0.0)
        .wrap(true)
        .build();
    // title.add_css_class("title-1");

    let soundfont_label = Label::builder().label("SoundFont:").xalign(0.0).build();
    let soundfont_combo = ComboBoxText::new();
    soundfont_combo.set_hexpand(true);

    let mut default_index: Option<u32> = None;
    for (index, soundfont) in soundfonts.iter().enumerate() {
        soundfont_combo.append_text(&player::soundfont_name(soundfont));
        if default_soundfont
            .as_ref()
            .is_some_and(|default| default == soundfont)
        {
            default_index = Some(index as u32);
        }
    }
    if let Some(index) = default_index {
        soundfont_combo.set_active(Some(index));
    } else if !soundfonts.is_empty() {
        soundfont_combo.set_active(Some(0));
    }
    soundfont_combo.set_sensitive(!soundfonts.is_empty());

    let soundfont_row = GtkBox::new(Orientation::Horizontal, 8);
    soundfont_row.append(&soundfont_label);
    soundfont_row.append(&soundfont_combo);

    let gain_label = Label::builder().label("Gain:").xalign(0.0).build();
    let gain_value_label = Label::builder()
        .label(format!("{:.2}", player.borrow().gain()))
        .xalign(1.0)
        .width_chars(4)
        .build();
    let gain_adjustment = Adjustment::new(player.borrow().gain(), 0.0, 1.0, 0.01, 0.05, 0.0);
    let gain_scale = Scale::builder()
        .orientation(Orientation::Horizontal)
        .adjustment(&gain_adjustment)
        .draw_value(false)
        .hexpand(true)
        .build();

    let gain_row = GtkBox::new(Orientation::Horizontal, 8);
    gain_row.append(&gain_label);
    gain_row.append(&gain_scale);
    gain_row.append(&gain_value_label);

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
    root.append(&soundfont_row);
    root.append(&gain_row);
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

    soundfont_combo.connect_changed({
        let soundfonts = Rc::clone(&soundfonts);
        let player = Rc::clone(&player);
        let status = status.clone();
        let stop_button = stop_button.clone();
        let resume_button = resume_button.clone();

        move |combo| {
            let Some(index) = combo.active() else {
                return;
            };
            let Some(soundfont) = soundfonts.get(index as usize) else {
                return;
            };

            player.borrow_mut().set_soundfont(soundfont.clone());
            status.remove_css_class("error");
            status.set_text(&format!(
                "SoundFont selected: {}",
                player::soundfont_name(soundfont)
            ));
            sync_controls(&player, &stop_button, &resume_button);
        }
    });

    gain_adjustment.connect_value_changed({
        let player = Rc::clone(&player);
        let gain_value_label = gain_value_label.clone();

        move |adjustment| {
            let gain = adjustment.value();
            player.borrow_mut().set_gain(gain);
            gain_value_label.set_text(&format!("{gain:.2}"));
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
