use std::fmt;
use std::sync::Arc;

use max_assets::WavClip;
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink, Source};

use super::{AudioBackend, PlayMode, MAX_CONCURRENT_SINKS};

/// Non-blocking rodio backend: one `Sink` per clip; the movie voice and the music
/// track keep their own sinks (gapless chunks, independent volumes).
pub struct RodioBackend {
    /// Keeps the cpal stream alive; on `Drop` playback stops.
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sinks: Vec<Sink>,
    /// Streaming voice of the MVE audio track (one sink, chunks are appended).
    movie_sink: Option<Sink>,
    /// Current music track (`D2`).
    music_sink: Option<Sink>,
    /// Single persistent unit sound (`SoundManager::m_sfx`): the idle/engine
    /// loop of the selected unit, its gain re-applied on every camera change.
    unit_loop_sink: Option<Sink>,
    unit_loop_gain: f32,
    volume: f32,
    music_volume: f32,
}

impl fmt::Debug for RodioBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RodioBackend")
            .field("sinks", &self.sinks.len())
            .field("movie", &self.movie_sink.is_some())
            .field("music", &self.music_sink.is_some())
            .field("unit_loop", &self.unit_loop_sink.is_some())
            .field("unit_loop_gain", &self.unit_loop_gain)
            .field("volume", &self.volume)
            .field("music_volume", &self.music_volume)
            .finish_non_exhaustive()
    }
}

impl RodioBackend {
    /// Opens the default output device.
    pub fn new() -> Result<Self, String> {
        let (stream, handle) = OutputStream::try_default().map_err(|error| error.to_string())?;

        Ok(Self {
            _stream: stream,
            handle,
            sinks: Vec::new(),
            movie_sink: None,
            music_sink: None,
            unit_loop_sink: None,
            unit_loop_gain: 1.0,
            volume: 1.0,
            music_volume: 1.0,
        })
    }
}

impl AudioBackend for RodioBackend {
    fn name(&self) -> &'static str {
        "rodio/cpal"
    }

    fn play(&mut self, clip: Arc<WavClip>, mode: PlayMode) -> Result<(), String> {
        self.play_scaled(clip, mode, 1.0)
    }

    fn play_scaled(&mut self, clip: Arc<WavClip>, mode: PlayMode, gain: f32) -> Result<(), String> {
        // Do not keep finished clips; the queue is limited so that frequent
        // clicks do not accumulate threads.
        self.sinks.retain(|sink| !sink.empty());

        if self.sinks.len() >= MAX_CONCURRENT_SINKS {
            self.sinks.remove(0).stop();
        }

        let sink = Sink::try_new(&self.handle).map_err(|error| error.to_string())?;
        // rodio accepts a `Vec`; the clip is in an `Arc`, so we clone the PCM buffer
        // (M.A.X. clips are short — units to hundreds of KB).
        let source = SamplesBuffer::new(clip.channels, clip.sample_rate, clip.samples.clone());

        if mode == PlayMode::Loop {
            sink.append(source.repeat_infinite());
        } else {
            sink.append(source);
        }

        sink.set_volume(self.volume * gain.clamp(0.0, 4.0));
        self.sinks.push(sink);

        Ok(())
    }

    fn stop_all(&mut self) {
        for sink in self.sinks.drain(..) {
            sink.stop();
        }

        self.stop_unit_loop();
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);

        for sink in &self.sinks {
            sink.set_volume(self.volume);
        }

        if let Some(sink) = &self.unit_loop_sink {
            sink.set_volume(self.volume * self.unit_loop_gain);
        }
    }

    fn play_unit_loop(&mut self, clip: Arc<WavClip>, gain: f32) -> Result<(), String> {
        self.stop_unit_loop();

        let sink = Sink::try_new(&self.handle).map_err(|error| error.to_string())?;
        let source = SamplesBuffer::new(clip.channels, clip.sample_rate, clip.samples.clone());

        sink.append(source.repeat_infinite());
        self.unit_loop_gain = gain.clamp(0.0, 4.0);
        sink.set_volume(self.volume * self.unit_loop_gain);
        self.unit_loop_sink = Some(sink);

        Ok(())
    }

    fn set_unit_loop_gain(&mut self, gain: f32) {
        self.unit_loop_gain = gain.clamp(0.0, 4.0);

        if let Some(sink) = &self.unit_loop_sink {
            sink.set_volume(self.volume * self.unit_loop_gain);
        }
    }

    fn stop_unit_loop(&mut self) {
        if let Some(sink) = self.unit_loop_sink.take() {
            sink.stop();
        }

        self.unit_loop_gain = 1.0;
    }

    fn play_pcm(&mut self, clip: Arc<WavClip>, gain: f32) -> Result<(), String> {
        // The movie audio is a stream of ~66 ms chunks: one sink, appended in order,
        // so consecutive frames do not click and do not fight the effect limit.
        if self.movie_sink.as_ref().is_none_or(Sink::empty) {
            let sink = Sink::try_new(&self.handle).map_err(|error| error.to_string())?;

            self.movie_sink = Some(sink);
        }

        let sink = self.movie_sink.as_mut().expect("movie sink");

        sink.set_volume(gain.clamp(0.0, 1.0));
        sink.append(SamplesBuffer::new(
            clip.channels,
            clip.sample_rate,
            clip.samples.clone(),
        ));

        Ok(())
    }

    fn stop_pcm(&mut self) {
        if let Some(sink) = self.movie_sink.take() {
            sink.stop();
        }
    }

    fn play_music(&mut self, clip: Arc<WavClip>, gain: f32) -> Result<(), String> {
        self.stop_music();

        let sink = Sink::try_new(&self.handle).map_err(|error| error.to_string())?;

        sink.append(SamplesBuffer::new(
            clip.channels,
            clip.sample_rate,
            clip.samples.clone(),
        ));
        sink.set_volume(self.music_volume * gain.clamp(0.0, 1.0));
        self.music_sink = Some(sink);

        Ok(())
    }

    fn stop_music(&mut self) {
        if let Some(sink) = self.music_sink.take() {
            sink.stop();
        }
    }

    fn set_music_volume(&mut self, volume: f32) {
        self.music_volume = volume.clamp(0.0, 1.0);

        if let Some(sink) = &self.music_sink {
            sink.set_volume(self.music_volume);
        }
    }

    fn music_playing(&self) -> bool {
        self.music_sink.as_ref().is_some_and(|sink| !sink.empty())
    }
}
