//! Music playback: track resolution, the looped stream and its volume.
//!
//! Split from `audio` under HR-2.2; behaviour-neutral.

use super::*;

impl AudioPlayer {
    /// Puts a music clip into the cache in advance (tests, built-in tracks).
    pub fn preload_music(&mut self, name: impl AsRef<str>, clip: WavClip) {
        let key = self.music_key(name.as_ref());

        self.music_cache.insert(key, Arc::new(clip));
    }
    /// Whether there is a music clip/file for the name.
    pub fn has_music(&self, name: &str) -> bool {
        self.resolve_music(name).is_some()
    }
    /// Currently requested music file name.
    pub fn music_name(&self) -> Option<&str> {
        self.music_name.as_deref()
    }
    /// Whether the backend still has the music track sounding.
    ///
    /// The silent backend cannot answer (it has no clock), so the music director only
    /// rotates tracks when [`Self::is_audible`] is true.
    pub fn music_playing(&self) -> bool {
        self.music_started && self.backend.music_playing()
    }
    /// Plays a music track by tag/name with gain (`music_level / 100`).
    ///
    /// Music has its own volume: [`Self::set_volume`] (effects) does not change it. A
    /// missing file is a diagnostic, never a blocking error.
    pub fn play_music(&mut self, name: &str, gain: f32) -> bool {
        self.stop_music();

        let Some(file_name) = self.resolve_music(name) else {
            self.push_error(format!("музыка {name:?}: нет файла или ссылки"));

            return false;
        };
        let Some(clip) = self.music_clip_for(&file_name) else {
            return false;
        };

        match self
            .backend
            .play_music(clip, gain.clamp(0.0, 1.0) * self.music_volume)
        {
            Ok(()) => {
                self.music_name = Some(file_name);
                self.music_started = true;
                self.plays += 1;

                true
            }
            Err(error) => {
                self.push_error(format!("{}: {error}", self.backend.name()));

                false
            }
        }
    }
    /// Stops the music track (the effects keep playing).
    pub fn stop_music(&mut self) {
        self.backend.stop_music();
        self.music_started = false;
        self.music_name = None;
    }
    /// Music volume 0.0..=1.0 (`music_level / 100`).
    pub fn set_music_volume(&mut self, volume: f32) {
        self.music_volume = volume.clamp(0.0, 1.0);
        self.backend.set_music_volume(self.music_volume);
    }
    /// Music volume.
    pub fn music_volume(&self) -> f32 {
        self.music_volume
    }
    /// `tag/name` → lowercase music file name, if a clip/file exists.
    pub(crate) fn resolve_music(&self, name: &str) -> Option<String> {
        let key = self.music_key(name);

        if self.music_cache.contains_key(&key) || self.files.contains_key(&key) {
            Some(key)
        } else {
            None
        }
    }
    /// Lowercase music file name: a tag with a resource reference resolves to its file,
    /// otherwise a short name gets the `.msc` extension.
    pub(crate) fn music_key(&self, name: &str) -> String {
        let lower = name.to_ascii_lowercase();

        if let Some(reference) = self.references.get(&name.to_ascii_uppercase()) {
            return reference.clone();
        }

        if lower.ends_with(".msc") || lower.ends_with(".wav") {
            lower
        } else {
            format!("{lower}.msc")
        }
    }
    /// Gets the music clip from the cache or opens and decodes the file.
    ///
    /// The `*.MSC` tracks are 16–18 MB WAV files, so they go through
    /// [`WavSource`]: `open` validates the RIFF headers without reading the audio,
    /// and the PCM is decoded immediately afterwards — at the first playback —
    /// reading the `data` chunk in pieces instead of holding the whole file next
    /// to the samples. Only preloaded/converted clips stay in the cache, the file
    /// is decoded on every track change (one track at a time).
    pub(crate) fn music_clip_for(&mut self, file_name: &str) -> Option<Arc<WavClip>> {
        if let Some(clip) = self.music_cache.get(file_name) {
            return Some(clip.clone());
        }

        let path = self.files.get(file_name)?.clone();

        match WavSource::open(&path).and_then(WavSource::decode) {
            Ok(clip) => Some(Arc::new(clip)),
            Err(error) => {
                self.push_error(format!("{}: {error}", path.display()));

                None
            }
        }
    }
}
