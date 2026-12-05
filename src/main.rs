use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, SelectionMode, glib,
};

const APP_ID: &str = "eu.dkvz.GtkMidiPlayer";
const DEFAULT_SOUNDFONT: &str = "/usr/share/sounds/sf2/default-GM.sf2";

fn main() -> glib::ExitCode {
    let app = Application::builder().application_id(APP_ID).build();

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
        } else {
            build_ui(app);
        }
    });

    app.run()
}

fn build_ui(app: &Application) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let tracks = Rc::new(scan_tracks(&cwd));
    let soundfont = soundfont_path();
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

    let title = Label::builder().label("MIDI Player").xalign(0.0).build();
    title.add_css_class("title-1");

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
    root.append(&title);
    root.append(&scrolled);
    root.append(&status);
    root.append(&controls);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("MIDI Player")
        .default_width(600)
        .default_height(420)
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

fn scan_tracks(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut tracks: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_midi_file(path))
        .collect();

    tracks.sort_by_key(|path| track_name(path).to_lowercase());
    tracks
}

fn is_midi_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("mid") || extension.eq_ignore_ascii_case("midi")
        })
}

fn track_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn soundfont_path() -> PathBuf {
    std::env::var_os("FLUIDSYNTH_SOUNDFONT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOUNDFONT))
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

struct Player {
    child: Option<Child>,
    paused: bool,
    current_track: Option<PathBuf>,
    soundfont: PathBuf,
}

impl Player {
    fn new(soundfont: PathBuf) -> Self {
        Self {
            child: None,
            paused: false,
            current_track: None,
            soundfont,
        }
    }

    fn play(&mut self, track: &Path) -> Result<(), String> {
        if !self.soundfont.is_file() {
            return Err(format!(
                "SoundFont not found at {}. Set FLUIDSYNTH_SOUNDFONT to a valid .sf2 file.",
                self.soundfont.display()
            ));
        }

        // Kill and reap any previous process before starting the next one.
        self.terminate();
        self.current_track = None;

        let child = Command::new("fluidsynth")
            .arg("-a")
            .arg("pulseaudio")
            .arg(&self.soundfont)
            .arg(track)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Failed to start fluidsynth: {error}"))?;

        self.child = Some(child);
        self.paused = false;
        self.current_track = Some(track.to_path_buf());

        Ok(())
    }

    fn pause(&mut self) -> Result<(), String> {
        let Some(child) = self.child.as_ref() else {
            return Err("Nothing is playing.".to_string());
        };

        if self.paused {
            return Ok(());
        }

        send_signal(child.id(), libc::SIGSTOP)
            .map_err(|error| format!("Could not pause fluidsynth: {error}"))?;
        self.paused = true;

        Ok(())
    }

    fn resume(&mut self) -> Result<(), String> {
        let Some(child) = self.child.as_ref() else {
            return Err("Nothing is paused.".to_string());
        };

        if !self.paused {
            return Ok(());
        }

        send_signal(child.id(), libc::SIGCONT)
            .map_err(|error| format!("Could not resume fluidsynth: {error}"))?;
        self.paused = false;

        Ok(())
    }

    fn terminate(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }

        self.paused = false;
    }

    fn poll_finished(&mut self) -> bool {
        let finished = match self.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(Some(_))),
            None => false,
        };

        if finished {
            self.child = None;
            self.paused = false;
        }

        finished
    }

    fn is_playing(&self) -> bool {
        self.child.is_some() && !self.paused
    }

    fn is_paused(&self) -> bool {
        self.child.is_some() && self.paused
    }

    fn current_track_name(&self) -> Option<String> {
        self.current_track.as_deref().map(track_name)
    }
}

fn send_signal(pid: u32, signal: libc::c_int) -> Result<(), std::io::Error> {
    let result = unsafe { libc::kill(pid as libc::pid_t, signal) };

    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
