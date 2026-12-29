use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fan {
    pub mode: i32,
    pub manual: i32,
    pub gpu: bool,
    pub points: [i32; 4],
    #[serde(default)]
    pub curved: bool,
}
impl Fan {
    pub fn at(&self, t: i32) -> i32 {
        let x = (t - 30).clamp(0, 60);
        let i = (x as usize / 20).min(2);
        if self.curved {
            let t = (x as usize - i * 20) as f64 / 20.;
            let [a, b, c, d] = self.segment(i);
            let u = 1. - t;
            return (a * u * u * u + 3. * b * u * u * t + 3. * c * u * t * t + d * t * t * t).round()
                as i32;
        }
        self.points[i] + ((self.points[i + 1] - self.points[i]) * (x - i as i32 * 20) + 10) / 20
    }
    // Monotone cubic Hermite tangents. Equal adjacent points stay flat.
    fn segment(&self, i: usize) -> [f64; 4] {
        let p = self.points.map(f64::from);
        let slope = |k: usize| match k {
            0 => p[1] - p[0],
            3 => p[3] - p[2],
            _ => {
                let a = p[k] - p[k - 1];
                let b = p[k + 1] - p[k];
                if a * b <= 0. {
                    0.
                } else {
                    2. * a * b / (a + b)
                }
            }
        };
        [
            p[i],
            p[i] + slope(i) / 3.,
            p[i + 1] - slope(i + 1) / 3.,
            p[i + 1],
        ]
    }
    pub fn path(&self, floor: i32) -> String {
        use std::fmt::Write;
        let y = |v: f64| (100. - v) * 174. / (100 - floor).max(1) as f64;
        let mut path = format!("M0 {:.3}", y(self.points[0] as f64));
        for i in 0..3 {
            let [_, b, c, d] = self.segment(i);
            let x = i * 100;
            if self.curved {
                let _ = write!(
                    path,
                    " C{:.3} {:.3} {:.3} {:.3} {} {:.3}",
                    x as f64 + 100. / 3.,
                    y(b),
                    x as f64 + 200. / 3.,
                    y(c),
                    x + 100,
                    y(d)
                );
            } else {
                let _ = write!(path, " L{} {:.3}", x + 100, y(d));
            }
        }
        path
    }
    pub fn adjust(&mut self, i: usize, n: i32) {
        let lo = if i == 0 { 0 } else { self.points[i - 1] };
        let hi = if i == 3 { 100 } else { self.points[i + 1] };
        self.points[i] = n.clamp(lo, hi)
    }
    pub fn valid(&self) -> bool {
        (0..=2).contains(&self.mode)
            && (0..=100).contains(&self.manual)
            && self.points[0] >= 0
            && self.points[3] <= 100
            && self.points.windows(2).all(|p| p[0] <= p[1])
    }
}
pub const BASE: [&str; 4] = ["System", "Silent", "Balanced", "Performance"];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub fans: [Fan; 5],
    pub smooth: bool,
    pub hysteresis: bool,
}
pub fn valid_name(n: &str) -> bool {
    !n.trim().is_empty() && n.chars().count() <= 24 && !n.chars().any(char::is_control)
}
impl Profile {
    fn preset(i: usize) -> Self {
        let points = [
            [20, 40, 70, 100],
            [20, 30, 55, 100],
            [25, 45, 75, 100],
            [40, 65, 90, 100],
        ][i];
        Self {
            name: BASE[i].into(),
            fans: std::array::from_fn(|j| Fan {
                mode: match i {
                    0 => 0,
                    2 => [0, 1, 1, 2, 0][j],
                    _ => 2,
                },
                manual: [62, 56, 32, 45, 48][j],
                curved: false,
                gpu: j == 4,
                points,
            }),
            smooth: true,
            hysteresis: true,
        }
    }
    pub fn valid(&self) -> bool {
        valid_name(&self.name) && self.fans.iter().all(Fan::valid)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Saved {
    Cpu(Fan),
    Case(Fan),
    Demo(Fan),
    // Preserve old settings on disk, but never offer these entries for use.
    #[serde(rename = "Lighting")]
    LegacyLighting {
        code: String,
        effect: i32,
        rate: i32,
        brightness: i32,
    },
}
impl Saved {
    pub fn valid(&self) -> bool {
        match self {
            Self::Cpu(f) => f.valid() && !f.gpu && f.manual >= 60 && f.points[0] >= 60,
            Self::Case(f) => f.valid() && f.manual >= 25 && f.points[0] >= 25,
            Self::Demo(f) => f.valid(),
            Self::LegacyLighting {
                code,
                effect,
                rate,
                brightness,
            } => {
                let hex = code.trim().strip_prefix('#').unwrap_or(code.trim());
                hex.len() == 6
                    && hex.bytes().all(|b| b.is_ascii_hexdigit())
                    && (0..4).contains(effect)
                    && (0..3).contains(rate)
                    && (0..=100).contains(brightness)
            }
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    // Only the validated MS-7C56 / NCT6687D layout, in CPU, rear, front order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ms7c56: Option<[Fan; 3]>,
    #[serde(default)]
    pub disable_update_checks: bool,
    #[serde(default)]
    pub saved: Vec<(String, Saved)>,
    #[serde(default)]
    pub banks: [Vec<crate::plans::Plan>; 2],
    #[serde(default)]
    pub gaming_seeded: [bool; 2],
    pub profiles: Vec<Profile>,
    pub names: [String; 5],
    #[serde(default)]
    pub aliases: std::collections::BTreeMap<usize, String>,
    pub active: usize,
    pub startup: usize,
    pub interval: usize,
    pub history: usize,
    pub fahrenheit: bool,
    #[serde(default)]
    pub iris: bool,
    pub graphs: bool,
    #[serde(default)]
    pub click_graphs: bool,
    pub reduce: bool,
    pub minimized: bool,
    pub close_tray: bool,
    pub minimize_tray: bool,
    pub launch: bool,
    pub use_startup: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            disable_update_checks: false,
            last_ms7c56: None,
            banks: Default::default(),
            gaming_seeded: [false; 2],
            saved: vec![],
            profiles: (0..4).map(Profile::preset).collect(),
            aliases: Default::default(),
            names: [
                "CPU fan",
                "Front intake",
                "Rear exhaust",
                "Top exhaust",
                "GPU fan",
            ]
            .map(String::from),
            active: 2,
            startup: 2,
            interval: 1,
            history: 1,
            fahrenheit: false,
            iris: false,
            graphs: true,
            click_graphs: false,
            reduce: true,
            minimized: false,
            close_tray: true,
            minimize_tray: false,
            launch: false,
            use_startup: false,
        }
    }
}
impl Config {
    pub fn unique(&self, name: &str, except: Option<usize>) -> bool {
        valid_name(name)
            && !self
                .profiles
                .iter()
                .enumerate()
                .any(|(i, p)| Some(i) != except && p.name.to_lowercase() == name.to_lowercase())
    }
    pub fn delete(&mut self) {
        let i = self.active;
        if i < 4 {
            return;
        }
        self.profiles.remove(i);
        self.active = 2;
        if self.startup == i {
            self.startup = 2
        } else if self.startup > i {
            self.startup -= 1
        }
    }
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("Aspa")
            .join("settings-v1.json")
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let mut c: Self = read_json(path)?;
        c.last_ms7c56 = c.last_ms7c56.filter(|fans| {
            fans.iter().all(Fan::valid) && !fans[0].gpu && fans.iter().any(|f| f.mode > 0)
        });
        if c.banks
            .iter()
            .enumerate()
            .any(|(i, bank)| !crate::plans::valid_bank(bank, i == 1))
            || c.saved.iter().any(|(n, p)| !valid_name(n) || !p.valid())
            || c.profiles.len() < 4
            || c.active >= c.profiles.len()
            || c.startup >= c.profiles.len()
            || c.interval > 3
            || c.history > 3
            || !c.aliases.values().all(|n| valid_name(n))
            || !c.names.iter().all(|n| valid_name(n))
            || !c.profiles.iter().all(Profile::valid)
            || !(0..4).all(|i| c.profiles[i] == Profile::preset(i))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if c.use_startup {
            c.active = c.startup
        }
        Ok(c)
    }
}
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    if fs::metadata(path)?.len() > 2_000_000 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::options()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        let bytes = serde_json::to_vec_pretty(value)?;
        if bytes.len() > 2_000_000 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Default, Clone, Copy)]
pub struct Response {
    last: Option<i32>,
}
impl Response {
    pub fn sample(&mut self, t: i32, p: &Profile) -> i32 {
        let old = self.last.unwrap_or(t);
        let next = if t >= old || !p.smooth {
            t
        } else {
            (old + t) / 2
        };
        let value = if p.hysteresis && next < old && old - next < 2 {
            old
        } else {
            next
        };
        self.last = Some(value);
        value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curve() {
        let mut f = Profile::preset(0).fans[0].clone();
        assert_eq!([0, 60, 115].map(|t| f.at(t)), [20, 55, 100]);
        f.adjust(1, 85);
        f.adjust(2, -1);
        assert_eq!(f.points, [20, 70, 70, 100]);
    }
    #[test]
    fn import_bounds() {
        let mut p = Profile::preset(1);
        p.fans[2].manual = 101;
        assert!(!p.valid());
        p.fans[2].manual = 50;
        p.fans[0].points[2] = 1;
        assert!(!p.valid())
    }
    #[test]
    fn rise_immediate() {
        let mut r = Response::default();
        let p = Profile::preset(2);
        r.sample(30, &p);
        assert_eq!(r.sample(90, &p), 90);
        assert_eq!(r.sample(89, &p), 90);
        assert_eq!(r.sample(60, &p), 75)
    }
    #[test]
    fn protected_presets() {
        let mut c = Config::default();
        c.delete();
        assert_eq!(c.profiles.len(), 4);
        assert!(!c.unique("balanced", None));
    }
    #[test]
    fn smooth_curve_is_monotone_and_hits_anchors() {
        let mut f = Profile::preset(2).fans[0].clone();
        f.curved = true;
        for pts in [
            [60, 60, 100, 100],
            [25, 26, 90, 98],
            [40, 60, 65, 100],
            [0, 0, 0, 0],
        ] {
            f.points = pts;
            assert_eq!([30, 50, 70, 90].map(|t| f.at(t)), pts);
            assert!((0..129).all(|t| f.at(t) <= f.at(t + 1)));
            assert_eq!(f.path(0).matches('C').count(), 3);
        }
    }
    #[test]
    fn profile_bounds() {
        let mut f = Fan {
            mode: 1,
            manual: 60,
            gpu: false,
            curved: false,
            points: [60, 65, 80, 100],
        };
        assert!(Saved::Cpu(f.clone()).valid());
        f.gpu = true;
        assert!(!Saved::Cpu(f.clone()).valid());
        assert!(Saved::Case(f.clone()).valid());
        f.manual = 24;
        assert!(!Saved::Case(f).valid());
        assert!(
            !Saved::LegacyLighting {
                code: "#112233".into(),
                brightness: 101,
                effect: 0,
                rate: 0
            }
            .valid()
        );
    }
    #[test]
    fn legacy_theme() {
        let mut data = serde_json::to_value(Config::default()).unwrap();
        data.as_object_mut().unwrap().remove("iris");
        data.as_object_mut().unwrap().remove("saved");
        data.as_object_mut().unwrap().remove("click_graphs");
        assert!(!serde_json::from_value::<Config>(data).unwrap().iris);
    }
    #[test]
    fn save_reload() {
        let mut c = Config::default();
        let path = std::env::temp_dir().join(format!("aspa-test-{}.json", std::process::id()));
        save(&path, &c).unwrap();
        assert!(Config::load(&path).unwrap().last_ms7c56.is_none());
        c.last_ms7c56 = Some(std::array::from_fn(|i| Fan {
            mode: [2, 0, 1][i],
            manual: [65, 50, 40][i],
            gpu: false,
            points: [60, 70, 90, 100],
            curved: true,
        }));
        save(&path, &c).unwrap();
        assert_eq!(Config::load(&path).unwrap().last_ms7c56, c.last_ms7c56);
        c.last_ms7c56.as_mut().unwrap()[0].gpu = true;
        save(&path, &c).unwrap();
        assert!(Config::load(&path).unwrap().last_ms7c56.is_none());
        c.last_ms7c56 = None;
        c.saved.push((
            "Night".into(),
            Saved::LegacyLighting {
                code: "#8855FF".into(),
                brightness: 47,
                effect: 1,
                rate: 2,
            },
        ));
        c.iris = true;
        c.names[0] = "Radiator".into();
        save(&path, &c).unwrap();
        assert!(Config::load(&path).unwrap().iris);
        assert_eq!(Config::load(&path).unwrap().saved[0].0, "Night");
        assert_eq!(Config::load(&path).unwrap().names, c.names);
        assert!(save(&path, &"a".repeat(2_000_001)).is_err());
        assert_eq!(Config::load(&path).unwrap().saved[0].0, "Night");
        fs::remove_file(path).unwrap();
    }
}
