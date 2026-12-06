use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::tracks::track_name;

const DEFAULT_SOUNDFONT_DIR: &str = "/usr/share/sounds/sf2";
const DEFAULT_SOUNDFONT_NAME: &str = "default-GM.sf2";
const DEFAULT_GAIN: f64 = 0.2;

pub(crate) fn soundfont_dir() -> PathBuf {
    PathBuf::from(DEFAULT_SOUNDFONT_DIR)
}

pub(crate) fn scan_soundfonts(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut soundfonts: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_sf2_file(path))
        .collect();

    soundfonts.sort_by_key(|path| soundfont_name(path).to_lowercase());
    soundfonts
}

pub(crate) fn default_soundfont_path(soundfonts: &[PathBuf]) -> Option<PathBuf> {
    soundfonts
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == DEFAULT_SOUNDFONT_NAME)
        })
        .cloned()
        .or_else(|| soundfonts.first().cloned())
}

fn is_sf2_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sf2"))
}

pub(crate) fn soundfont_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub(crate) struct Player {
    child: Option<Child>,
    paused: bool,
    current_track: Option<PathBuf>,
    soundfont: PathBuf,
    gain: f64,
}

impl Player {
    pub(crate) fn new(soundfont: Option<PathBuf>) -> Self {
        Self {
            child: None,
            paused: false,
            current_track: None,
            soundfont: soundfont.unwrap_or_else(|| soundfont_dir().join(DEFAULT_SOUNDFONT_NAME)),
            gain: DEFAULT_GAIN,
        }
    }

    pub(crate) fn set_soundfont(&mut self, soundfont: PathBuf) {
        if self.soundfont == soundfont {
            return;
        }

        self.terminate();
        self.current_track = None;
        self.soundfont = soundfont;
    }

    pub(crate) fn set_gain(&mut self, gain: f64) {
        self.gain = gain.clamp(0.0, 1.0);
    }

    pub(crate) fn gain(&self) -> f64 {
        self.gain
    }


    pub(crate) fn play(&mut self, track: &Path) -> Result<(), String> {
        if !self.soundfont.is_file() {
            return Err(format!(
                "SoundFont not found at {}. Select a valid .sf2 file.",
                self.soundfont.display()
            ));
        }

        // Kill and reap any previous process before starting the next one.
        self.terminate();
        self.current_track = None;

        let child = Command::new("fluidsynth")
            .arg("-a")
            .arg("pulseaudio")
            .arg("-g")
            .arg(format!("{:.2}", self.gain))
            // `-ni`: disable MIDI input and the interactive shell. Without `-i`,
            // fluidsynth reads EOF from stdin and aborts immediately; with `-i`
            // it plays the files and exits once playback has finished.
            .arg("-ni")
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

    pub(crate) fn pause(&mut self) -> Result<(), String> {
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

    pub(crate) fn resume(&mut self) -> Result<(), String> {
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

    pub(crate) fn terminate(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }

        self.paused = false;
    }

    pub(crate) fn poll_finished(&mut self) -> bool {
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

    pub(crate) fn is_playing(&self) -> bool {
        self.child.is_some() && !self.paused
    }

    pub(crate) fn is_paused(&self) -> bool {
        self.child.is_some() && self.paused
    }

    pub(crate) fn current_track_name(&self) -> Option<String> {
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
