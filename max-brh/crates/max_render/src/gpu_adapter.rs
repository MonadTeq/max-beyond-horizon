//! GPU adapter selection of the presentation device (`gpu-aa-design.md`,
//! "GPU adapter choice" of the `Setup` dialog).
//!
//! The anti-aliasing device is a Vulkan device (`aa ≠ Off`): SDL 3.5 picks the
//! physical adapter itself, and the only choice it exposes to an application is
//! the **power class** ([`GpuAdapterClass`], the
//! `SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN` device property). The
//! `Setup` dialog therefore lists the adapter name behind each class
//! ([`GpuAdapters::names`], probed once by `GpuPresenter::probe_adapters`) and
//! `display.gpu_adapter` stores the **name** of the chosen adapter; this module
//! maps that name back to the class the device is recreated with.
//!
//! Everything here is pure: names, matching and the fallback rule are unit-tested
//! without a device. `max_render::gpu_present` only feeds the class to SDL and
//! reports the name SDL really selected, so a machine whose driver changed its
//! string falls back to [`GpuAdapterClass::HighPerformance`] (with a log line)
//! instead of failing to start.

/// The settings-file token that asks SDL to choose the adapter (`display.gpu_adapter`).
pub const AUTO_ADAPTER: &str = "auto";

/// Which class of Vulkan adapter the presentation device is created on.
///
/// SDL ranks a discrete GPU above an integrated one and, with `preferlowpower`,
/// the integrated one above the discrete one; between two adapters of the same
/// class it picks the one with more device-local memory. This is the only
/// adapter choice the SDL3 GPU API exposes (there is no adapter index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GpuAdapterClass {
    /// Discrete / fastest adapter (SDL's default).
    #[default]
    HighPerformance,
    /// Integrated / low-power adapter (`preferlowpower`).
    LowPower,
}

impl GpuAdapterClass {
    /// Every class, in display order.
    pub const ALL: [Self; 2] = [Self::HighPerformance, Self::LowPower];

    /// The value of SDL's `preferlowpower` device property.
    pub const fn prefer_low_power(self) -> bool {
        matches!(self, Self::LowPower)
    }

    /// Token of the class in `settings.jsonc` and in the logs.
    pub const fn label(self) -> &'static str {
        match self {
            Self::HighPerformance => "high-performance",
            Self::LowPower => "low-power",
        }
    }

    /// Class from its token (`high-performance`, `low-power`, plus the aliases
    /// `discrete`/`integrated` and `high`/`low`), case-insensitive.
    ///
    /// The tokens are accepted so a hand-written `display.gpu_adapter` can name
    /// the class when the adapter name is not known (or when the string changed
    /// with a driver update).
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();

        if value.eq_ignore_ascii_case("high-performance")
            || value.eq_ignore_ascii_case("discrete")
            || value.eq_ignore_ascii_case("high")
        {
            Some(Self::HighPerformance)
        } else if value.eq_ignore_ascii_case("low-power")
            || value.eq_ignore_ascii_case("integrated")
            || value.eq_ignore_ascii_case("low")
        {
            Some(Self::LowPower)
        } else {
            None
        }
    }
}

/// `display.gpu_adapter` of the presentation: the requested adapter.
///
/// `None` and the [`AUTO_ADAPTER`] token both mean "let SDL pick" (the
/// high-performance class, SDL's own default). A named adapter is matched against
/// the probed list; a class token is also accepted.
pub fn requested_adapter<'a>(value: Option<&'a str>) -> Option<&'a str> {
    match value.map(str::trim) {
        None | Some("") => None,
        Some(value) if value.eq_ignore_ascii_case(AUTO_ADAPTER) => None,
        Some(value) => Some(value),
    }
}

/// The adapters SDL can create the presentation device on, by class.
///
/// Produced by `GpuPresenter::probe_adapters`: one device-creation probe per
/// class. A machine with a single adapter reports the same name for both probes;
/// [`Self::new`] collapses that to one entry, so the dialog never shows a
/// duplicate and `display.gpu_adapter` cannot select a class that does not exist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GpuAdapters {
    high: Option<String>,
    low: Option<String>,
}

impl GpuAdapters {
    /// Adapters of the two probes; an empty name and a name repeated by the
    /// other class are dropped.
    pub fn new(high: Option<String>, low: Option<String>) -> Self {
        let clean = |name: Option<String>| {
            name.map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
        };
        let high = clean(high);
        let low = clean(low).filter(|low| Some(low) != high.as_ref());

        Self { high, low }
    }

    /// Name of the high-performance adapter, if the probe found one.
    pub fn high(&self) -> Option<&str> {
        self.high.as_deref()
    }

    /// Name of the low-power adapter, if it differs from the high-performance one.
    pub fn low(&self) -> Option<&str> {
        self.low.as_deref()
    }

    /// No adapter could be probed (no Vulkan device): the dialog shows `Auto` only.
    pub fn is_empty(&self) -> bool {
        self.high.is_none() && self.low.is_none()
    }

    /// Names of the selectable adapters, in dialog order (there is no adapter
    /// index, so a class with no reported name is not selectable).
    pub fn names(&self) -> Vec<String> {
        [self.high.as_ref(), self.low.as_ref()]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    /// Name of one class, if the probe reported it.
    pub fn name_of(&self, class: GpuAdapterClass) -> Option<&str> {
        match class {
            GpuAdapterClass::HighPerformance => self.high(),
            GpuAdapterClass::LowPower => self.low(),
        }
    }

    /// Class of a probed adapter name (exact, then case-insensitive).
    pub fn class_of(&self, name: &str) -> Option<GpuAdapterClass> {
        let name = name.trim();

        for class in GpuAdapterClass::ALL {
            if let Some(known) = self.name_of(class) {
                if known == name || known.eq_ignore_ascii_case(name) {
                    return Some(class);
                }
            }
        }

        // A hand-written class token selects the class even when its name is not
        // the one the driver reports today.
        GpuAdapterClass::parse(name).filter(|class| self.name_of(*class).is_some())
    }

    /// Resolves `display.gpu_adapter` into the class the device is created with.
    ///
    /// * no request (`None`/`auto`) — [`GpuAdapterClass::HighPerformance`] (SDL's
    ///   default), [`GpuAdapterResolution::requested`] `None`, no fallback;
    /// * a probed name or a class token — that class;
    /// * an unknown name (the adapter was removed, the driver renamed it, the
    ///   probe found nothing) — the high-performance class and
    ///   [`GpuAdapterResolution::fell_back`] `true`, so the caller can log the
    ///   visible fallback instead of silently ignoring the setting.
    pub fn resolve(&self, requested: Option<&str>) -> GpuAdapterResolution {
        let Some(requested) = requested_adapter(requested) else {
            return GpuAdapterResolution {
                class: GpuAdapterClass::HighPerformance,
                requested: None,
                fell_back: false,
            };
        };

        let class = self.class_of(requested).unwrap_or_default();

        GpuAdapterResolution {
            class,
            requested: Some(requested.to_string()),
            fell_back: self.class_of(requested).is_none(),
        }
    }
}

/// The outcome of [`GpuAdapters::resolve`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapterResolution {
    /// Class the presentation device is created on.
    pub class: GpuAdapterClass,
    /// The requested name/token, if any (`None` — auto).
    pub requested: Option<String>,
    /// The request named an adapter/class that is not available, so `class` is
    /// the high-performance fallback.
    pub fell_back: bool,
}

impl GpuAdapterResolution {
    /// Name of the adapter behind the resolved class, when known.
    pub fn name<'a>(&self, adapters: &'a GpuAdapters) -> Option<&'a str> {
        adapters.name_of(self.class)
    }
}

#[cfg(test)]
#[path = "gpu_adapter_tests.rs"]
mod tests;
