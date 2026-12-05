use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::tracks::track_name;

const DEFAULT_SOUNDFONT: &str = "/usr/share/sounds/sf2/default-GM.sf2";

pub(crate) fn soundfont_path() -> PathBuf {
    std::env::var_os("FLUIDSYNTH_SOUNDFONT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOUNDFONT))
}

pub(crate) struct Player {
    child: Option<Child>,
    paused: bool,
    current_track: Option<PathBuf>,
    soundfont: PathBuf,
}

impl Player {
    pub(crate) fn new(soundfont: PathBuf) -> Self {
        Self {
            child: None,
            paused: false,
            current_track: None,
            soundfont,
        }
    }

    pub(crate) fn play(&mut self, track: &Path) -> Result<(), String> {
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
