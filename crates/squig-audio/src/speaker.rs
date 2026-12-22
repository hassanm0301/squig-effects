// SPDX-License-Identifier: GPL-3.0-or-later
//! Hands the samples to the sound system.

use crate::{AudioError, Mixer};
use futures::executor::block_on;
use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{
    ChannelMap, PlaybackStreamParams, Prop, Props, SampleFormat, SampleSpec,
};
use pulseaudio::{AsPlaybackSource, Client, ClientError};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Plays a sound and returns when it is over.
pub type Speaker = fn(Mixer) -> Result<(), AudioError>;

const BYTES_PER_FRAME: usize = 2 * size_of::<f32>();
/// Sound that waits in the sound system, in milliseconds. Little enough that changes are heard at once.
const BUFFER: u32 = 80;
const REQUEST: u32 = 20;
const COOKIE_LENGTH: usize = 256;

fn connect() -> Result<Client, ClientError> {
    let path = pulseaudio::socket_path_from_env().ok_or(ClientError::ServerUnavailable)?;
    let socket = UnixStream::connect(path)?;
    // PipeWire refuses a cookie of another length, but does not look at what is in it. There is no file until
    // a program with PulseAudio's own library has run.
    let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok());
    let cookie = cookie.filter(|cookie| cookie.len() == COOKIE_LENGTH);
    let cookie = cookie.unwrap_or_else(|| vec![0; COOKIE_LENGTH]);
    Client::new_unix(c"Squig Effects", socket, Some(cookie))
}

/// Plays through PipeWire's PulseAudio service, which EasyEffects needs as well.
pub fn play(mut mixer: Mixer) -> Result<(), AudioError> {
    let client = connect().map_err(|error| AudioError::NoServer(error.to_string()))?;
    let bytes = |milliseconds: u32| mixer.rate() * milliseconds / 1000 * BYTES_PER_FRAME as u32;
    let mut props = Props::new();
    props.set(Prop::MediaName, c"Test sound");
    props.set(Prop::ApplicationId, c"io.github.squigeffects");
    props.set(Prop::ApplicationIconName, c"io.github.squigeffects");
    let params = PlaybackStreamParams {
        sample_spec: SampleSpec {
            format: SampleFormat::Float32Le,
            channels: 2,
            sample_rate: mixer.rate(),
        },
        channel_map: ChannelMap::stereo(),
        buffer_attr: BufferAttr {
            target_length: bytes(BUFFER),
            minimum_request_length: bytes(REQUEST),
            ..BufferAttr::default()
        },
        flags: StreamFlags {
            adjust_latency: true,
            ..StreamFlags::default()
        },
        props,
        ..PlaybackStreamParams::default()
    };
    let mut samples = Vec::new();
    let source = move |buffer: &mut [u8]| {
        samples.resize(buffer.len() / BYTES_PER_FRAME * 2, 0.0);
        let count = mixer.fill(&mut samples) * 2;
        for (bytes, sample) in buffer.as_chunks_mut().0.iter_mut().zip(&samples[..count]) {
            *bytes = sample.to_le_bytes();
        }
        count * size_of::<f32>()
    };
    let stream = client.create_playback_stream(params, source.as_playback_source());
    let stream = block_on(stream).map_err(|error| AudioError::NoServer(error.to_string()))?;
    block_on(stream.play_all()).map_err(|error| AudioError::Stopped(error.to_string()))
}

/// Takes the samples as fast as a sound system would, but nobody hears them. For made-up data and tests.
pub fn pretend(mut mixer: Mixer) -> Result<(), AudioError> {
    let frames = mixer.rate() as usize * REQUEST as usize / 1000;
    let mut buffer = vec![0.0; frames * 2];
    while mixer.fill(&mut buffer) > 0 {
        std::thread::sleep(Duration::from_millis(REQUEST.into()));
    }
    Ok(())
}
