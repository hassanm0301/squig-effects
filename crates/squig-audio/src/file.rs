// SPDX-License-Identifier: GPL-3.0-or-later
//! Playing an audio file. It is decoded on a thread of its own, a little ahead of what is heard.

use crate::AudioError;
use crate::controls::Controls;
use std::fs::File;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel};
use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::{Time, TimeBase};

/// Decoded parts that wait to be heard. One is about 20 to 90 ms long.
const WAITING: usize = 12;

struct Part {
    /// Number of the jump that this part comes after.
    seek: u32,
    /// Place in the file, in seconds.
    start: f64,
    /// Nothing at the end of the file.
    frames: Vec<[f32; 2]>,
}

pub struct Track {
    pub rate: u32,
    parts: Receiver<Part>,
    seeks: Sender<(u32, f64)>,
    seek: u32,
    part: Part,
    next: usize,
    ended: bool,
}

struct Decoding {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    time_base: TimeBase,
}

impl Decoding {
    fn open(path: &Path) -> Result<(Self, u32, f64), AudioError> {
        let failed = |error: Error| match error {
            Error::IoError(error) if error.kind() != std::io::ErrorKind::UnexpectedEof => {
                AudioError::file(path, error)
            }
            _ => AudioError::Unsupported(path.to_owned()),
        };
        let unsupported = || AudioError::Unsupported(path.to_owned());
        let file = File::open(path).map_err(|error| AudioError::file(path, error))?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ending) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ending);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .map_err(failed)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(unsupported)?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio());
        let params = params.ok_or_else(unsupported)?;
        let rate = params.sample_rate.filter(|rate| *rate > 0);
        let rate = rate.ok_or_else(unsupported)?;
        let time_base = track.time_base.or_else(|| TimeBase::try_from_recip(rate));
        let time_base = time_base.ok_or_else(unsupported)?;
        let length = track.duration.and_then(|d| time_base.calc_duration(d));
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &Default::default())
            .map_err(failed)?;
        let decoding = Self {
            track: track.id,
            format,
            decoder,
            time_base,
        };
        Ok((
            decoding,
            rate,
            length.map_or(0.0, |time| time.as_secs_f64()),
        ))
    }

    /// The next part, or `None` at the end of the file.
    fn next(&mut self, seek: u32) -> Option<Part> {
        let mut samples: Vec<f32> = Vec::new();
        // Whatever cannot be read any further counts as the end.
        while let Some(packet) = self.format.next_packet().ok()? {
            if packet.track_id != self.track {
                continue;
            }
            let start = self.time_base.calc_time_saturating(packet.pts);
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    let channels = buffer.num_planes();
                    buffer.copy_to_vec_interleaved(&mut samples);
                    if channels == 0 || samples.is_empty() {
                        continue;
                    }
                    let frames = samples.chunks_exact(channels);
                    // More than two channels start with the front left and right.
                    let frames = frames.map(|f| [f[0], f[channels.min(2) - 1]]).collect();
                    return Some(Part {
                        seek,
                        start: start.as_secs_f64(),
                        frames,
                    });
                }
                // A damaged part of a file is skipped.
                Err(Error::DecodeError(reason)) => tracing::info!("skipped a part: {reason}"),
                Err(_) => return None,
            }
        }
        None
    }

    fn seek(&mut self, seconds: f64) {
        let Some(time) = Time::try_from_secs_f64(seconds) else {
            return;
        };
        let place = SeekTo::Time {
            time,
            track_id: Some(self.track),
        };
        if let Err(error) = self.format.seek(SeekMode::Accurate, place) {
            tracing::info!("cannot go to {seconds} s: {error}");
        }
        self.decoder.reset();
    }

    /// Decodes until nobody listens any more.
    fn run(mut self, parts: &SyncSender<Part>, seeks: &Receiver<(u32, f64)>) {
        let mut number = 0;
        loop {
            // Only the last of several jumps counts.
            if let Some((seek, seconds)) = seeks.try_iter().last() {
                number = seek;
                self.seek(seconds);
            }
            if let Some(part) = self.next(number) {
                if parts.send(part).is_err() {
                    return;
                }
                continue;
            }
            let end = Part {
                seek: number,
                start: 0.0,
                frames: Vec::new(),
            };
            if parts.send(end).is_err() {
                return;
            }
            // The user may still go back.
            let Ok((seek, seconds)) = seeks.recv() else {
                return;
            };
            number = seek;
            self.seek(seconds);
        }
    }
}

impl Track {
    pub fn open(path: &Path, controls: &Controls) -> Result<Self, AudioError> {
        let (decoding, rate, duration) = Decoding::open(path)?;
        controls.report_duration(duration);
        let (send_parts, parts) = sync_channel(WAITING);
        let (seeks, receive_seeks) = channel();
        std::thread::spawn(move || decoding.run(&send_parts, &receive_seeks));
        let mut track = Self {
            rate,
            parts,
            seeks,
            seek: 0,
            part: Part {
                seek: 0,
                start: 0.0,
                frames: Vec::new(),
            },
            next: 0,
            ended: false,
        };
        // Starts with sound instead of a gap.
        if let Ok(part) = track.parts.recv() {
            track.take(part);
        }
        Ok(track)
    }

    fn take(&mut self, part: Part) {
        if part.seek == self.seek {
            self.ended = part.frames.is_empty();
            self.part = part;
            self.next = 0;
        }
    }

    /// Returns whether the sound goes on somewhere else.
    pub fn follow(&mut self, controls: &Controls) -> bool {
        let (seek, seconds) = controls.seeks();
        if seek != self.seek {
            self.seek = seek;
            self.ended = false;
            self.part.start = seconds;
            self.part.frames.clear();
            self.next = 0;
            let _ = self.seeks.send((seek, seconds));
            controls.report_position(seconds);
            return true;
        }
        let place = self.part.start + self.next as f64 / f64::from(self.rate);
        controls.report_position(place);
        false
    }

    /// The next pair of samples: silence if the file is read too slowly, `None` at its end.
    pub fn next(&mut self) -> Option<[f64; 2]> {
        while self.next >= self.part.frames.len() && !self.ended {
            match self.parts.try_recv() {
                Ok(part) => self.take(part),
                Err(TryRecvError::Empty) => return Some([0.0; 2]),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
        let frame = self.part.frames.get(self.next)?;
        self.next += 1;
        Some(frame.map(f64::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mixer, Sound};
    use std::sync::Arc;
    use std::time::Duration;

    /// A WAV file in which every second has a level of its own on the left, and silence on the right.
    fn write_wav(path: &Path, rate: u32, seconds: u32) {
        let mut data = Vec::new();
        for n in 0..rate * seconds {
            let level = 1000 * (n / rate + 1);
            data.extend((level as i16).to_le_bytes());
            data.extend(0_i16.to_le_bytes());
        }
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(2_u16.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend((rate * 4).to_le_bytes());
        file.extend(4_u16.to_le_bytes());
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        std::fs::write(path, file).unwrap();
    }

    /// Plays until the end or for some seconds. Waits for the decoder, as real time would.
    fn listen(mixer: &mut Mixer, seconds: f64) -> Vec<[f32; 2]> {
        let mut heard = Vec::new();
        let mut buffer = [0.0; 512];
        while (heard.len() as f64) < seconds * f64::from(mixer.rate()) {
            let count = mixer.fill(&mut buffer);
            if count == 0 {
                break;
            }
            heard.extend(buffer[..count * 2].as_chunks::<2>().0);
            std::thread::sleep(Duration::from_micros(200));
        }
        heard
    }

    /// Which second of the file is heard.
    fn second(frame: [f32; 2]) -> i32 {
        (frame[0] * 32768.0 / 1000.0).round() as i32
    }

    #[test]
    fn plays_a_file_and_goes_to_other_places() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sound.wav");
        write_wav(&path, 8000, 9);
        let controls = Arc::new(Controls::default());
        controls.set_level(1.0, 0.0);
        let mut mixer = Mixer::new(&Sound::File(path), Arc::clone(&controls)).unwrap();
        assert_eq!((mixer.rate(), controls.duration()), (8000, 9.0));

        let heard = listen(&mut mixer, 1.5);
        assert_eq!(second(heard[4000]), 1);
        assert_eq!(second(heard[11000]), 2);
        assert_eq!(heard[4000][1], 0.0);
        assert!((controls.position() - 1.5).abs() < 0.1);

        controls.seek(6.5);
        let heard = listen(&mut mixer, 0.9);
        assert_eq!(second(heard[heard.len() - 1]), 8);
        assert!((controls.position() - 7.4).abs() < 0.3);
        // It ends by itself, and the user can go back until then.
        controls.seek(2.5);
        listen(&mut mixer, 0.4);
        controls.seek(8.5);
        let heard = listen(&mut mixer, 9.0);
        assert!(heard.len() < 8000);
        assert_eq!(mixer.fill(&mut [0.0; 64]), 0);
    }

    #[test]
    fn says_what_is_wrong_with_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let open = |path: &Path| {
            let sound = Sound::File(path.to_owned());
            Mixer::new(&sound, Arc::new(Controls::default())).err()
        };
        let missing = dir.path().join("Missing.flac");
        assert!(matches!(open(&missing), Some(AudioError::File { .. })));
        for (name, content) in [("Text.mp3", "no music"), ("Empty.wav", "")] {
            let path = dir.path().join(name);
            std::fs::write(&path, content).unwrap();
            assert_eq!(open(&path), Some(AudioError::Unsupported(path)));
        }
    }
}
