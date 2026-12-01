//! Short, embedded chimes for break reminders.
//!
//! The reminder worker and the Settings preview both go through here. A
//! dedicated thread owns the output device (cpal streams are not `Sync` on all
//! platforms) and plays sounds received over a channel, so callers never block
//! on audio setup. If there is no device — or decoding fails — the error is
//! logged and ignored, so a silent machine never interrupts a notification.

use std::io::Cursor;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;

use rodio::{Decoder, OutputStreamBuilder, Sink};

/// Which chime to play. Distinct sounds make the two reminders recognisable
/// without looking at the notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderSound {
    Eye,
    Move,
}

const EYE_CHIME: &[u8] = include_bytes!("../assets/eye_break.wav");
const MOVE_CHIME: &[u8] = include_bytes!("../assets/move.wav");

static SENDER: OnceLock<Option<Sender<ReminderSound>>> = OnceLock::new();

fn sender() -> Option<&'static Sender<ReminderSound>> {
    SENDER
        .get_or_init(|| {
            let (sender, receiver) = mpsc::channel();
            match thread::Builder::new()
                .name("devvisor-audio".into())
                .spawn(move || run(receiver))
            {
                // Dropping the handle detaches the thread; it lives for the
                // process lifetime, just like the reminder worker.
                Ok(_) => Some(sender),
                Err(error) => {
                    eprintln!("Could not start the audio worker: {error}");
                    None
                }
            }
        })
        .as_ref()
}

/// Owned by the audio thread for its whole lifetime: the stream must stay
/// alive for the mixer's sink to keep producing sound.
fn run(receiver: Receiver<ReminderSound>) {
    let stream = match OutputStreamBuilder::open_default_stream() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("Could not open an audio output device: {error}");
            return;
        }
    };
    let sink = Sink::connect_new(stream.mixer());

    while let Ok(sound) = receiver.recv() {
        let bytes = match sound {
            ReminderSound::Eye => EYE_CHIME,
            ReminderSound::Move => MOVE_CHIME,
        };
        match Decoder::new(Cursor::new(bytes)) {
            Ok(source) => sink.append(source),
            Err(error) => eprintln!("Could not decode reminder chime: {error}"),
        }
    }
}

/// Queue a chime for playback. Failures are non-fatal by design: notifications
/// are the primary signal and must still be delivered when audio is unavailable.
pub fn play_reminder_sound(sound: ReminderSound) {
    let Some(sender) = sender() else {
        return;
    };
    if let Err(error) = sender.send(sound) {
        eprintln!("Audio worker is no longer running: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_chimes_are_valid_wav_files() {
        for bytes in [EYE_CHIME, MOVE_CHIME] {
            assert!(bytes.len() > 44);
            assert_eq!(&bytes[0..4], b"RIFF");
            assert_eq!(&bytes[8..12], b"WAVE");
            Decoder::new(Cursor::new(bytes)).expect("embedded chime must decode");
        }
    }
}
