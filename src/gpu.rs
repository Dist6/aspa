//! GPU monitoring never sends control commands.
mod nvapi;
mod nvml;
mod power;
use nvapi::Nvapi;
use nvml::Nvml;
pub use power::serve;

enum Backend {
    Light(Nvapi),
    Standard(Nvml),
}
pub struct Gpu {
    backend: Backend,
    pub limits: Option<(u32, u32)>,
    details: Option<power::Details>,
}
impl Gpu {
    pub fn open() -> Option<Self> {
        if let Some(g) = Nvapi::open() {
            return Some(Self {
                limits: Some(g.limits),
                backend: Backend::Light(g),
                details: None,
            });
        }
        let g = Nvml::open()?;
        Some(Self {
            limits: g.limits,
            backend: Backend::Standard(g),
            details: None,
        })
    }
    pub fn temperature(&self) -> Option<i32> {
        match &self.backend {
            Backend::Light(g) => g.temperature(),
            Backend::Standard(g) => g.temperature(),
        }
    }
    pub fn fans(&self) -> Vec<(Option<i32>, Option<i32>)> {
        match &self.backend {
            Backend::Light(g) => g.fans(),
            Backend::Standard(g) => (0..g.fans).map(|i| g.fan(i as u32)).collect(),
        }
    }
    pub fn activity(&self) -> String {
        match &self.backend {
            Backend::Standard(g) => g.activity(),
            Backend::Light(g) => {
                let load = g.load().map_or_else(|| "—".into(), |v| format!("{v}%"));
                let power = self
                    .details
                    .as_ref()
                    .and_then(power::Details::milliwatts)
                    .map_or_else(|| "—".into(), |v| format!("{:.1} W", v as f32 / 1000.));
                format!("{load}  ·  {power}")
            }
        }
    }
    pub fn details(&mut self, visible: bool) {
        if !visible {
            self.details = None;
        } else if self.details.is_none() && matches!(self.backend, Backend::Light(_)) {
            self.details = Some(power::Details::start());
        }
    }
}
#[test]
#[ignore = "Requires explicit NVIDIA read-only access"]
fn probe() {
    let g = Gpu::open().unwrap();
    println!(
        "light={} {:?} {:?} {} {:?}",
        matches!(g.backend, Backend::Light(_)),
        g.temperature(),
        g.fans(),
        g.activity(),
        g.limits
    );
}
