//! Loading a fan profile only populates its editor. Apply remains a separate operation.
use crate::{
    model::{Fan, Saved, valid_name},
    *,
};

fn describe(profile: &Saved) -> String {
    match profile {
        Saved::LegacyLighting { .. } => String::new(),
        Saved::Cpu(f) | Saved::Case(f) | Saved::Demo(f) => match f.mode {
            1 => format!("Manual  ·  {}%", f.manual),
            2 => format!(
                "{} curve  ·  {}–{}%",
                if f.gpu { "GPU" } else { "CPU" },
                f.points[0],
                f.points[3]
            ),
            _ => "System control".into(),
        },
    }
}
impl App {
    fn store_profiles(&self, u: &Aspa) -> bool {
        if self.preview || self.writable && crate::model::save(&Config::path(), &self.c).is_ok() {
            return true;
        }
        u.set_profile_feedback("Couldn’t save changes. Check folder access and disk space.".into());
        false
    }

    pub fn saved_action(&mut self, u: &Aspa, op: i32, index: i32) {
        if u.get_panel() != 1 {
            return;
        }
        if op != 0 && !u.get_library() {
            return;
        }
        let cpu = u.get_selected() == 0;
        let demo = self.monitor.demo;
        let fits = |p: &Saved| match p {
            Saved::LegacyLighting { .. } => false,
            Saved::Cpu(_) => !demo && cpu,
            Saved::Case(_) => !demo && !cpu,
            Saved::Demo(_) => demo,
        };
        let row = self
            .c
            .saved
            .iter()
            .enumerate()
            .filter(|(_, (_, p))| fits(p))
            .nth(index as usize)
            .map(|(i, _)| i);
        match op {
            0 => {
                u.set_profile_name("".into());
                u.set_profile_feedback("".into());
                u.set_library(true);
            }
            1 => {
                let name = u.get_profile_name().trim().to_string();
                if !valid_name(&name)
                    || self
                        .c
                        .saved
                        .iter()
                        .any(|(n, p)| fits(p) && n.to_lowercase() == name.to_lowercase())
                {
                    u.set_profile_feedback(
                        if valid_name(&name) {
                            "That name is taken. Choose a different one."
                        } else {
                            "Use 1–24 characters for the preset name."
                        }
                        .into(),
                    );
                    return;
                }
                let p = {
                    let f = Fan {
                        mode: u.get_mode(),
                        curved: u.get_curved(),
                        manual: u.get_speed(),
                        gpu: u.get_sensor() == 1,
                        points: std::array::from_fn(|i| u.get_points().row_data(i).unwrap_or(-1)),
                    };
                    if demo {
                        Saved::Demo(f)
                    } else if cpu {
                        Saved::Cpu(f)
                    } else {
                        Saved::Case(f)
                    }
                };
                if !p.valid() {
                    u.set_tip("Check the speed and curve values before saving.".into());
                    return;
                }
                self.c.saved.push((name, p));
                if !self.store_profiles(u) {
                    self.c.saved.pop();
                    return;
                }
                u.set_profile_feedback("Preset saved. Fan control is unchanged.".into());
                u.set_profile_name("".into());
            }
            2 => {
                let Some(i) = row else { return };
                match &self.c.saved[i].1 {
                    Saved::LegacyLighting { .. } => return,
                    Saved::Cpu(f) | Saved::Case(f) | Saved::Demo(f) => {
                        let min = u.get_minimum();
                        if f.mode == 1 && f.manual < min || f.mode == 2 && f.points[0] < min {
                            u.set_tip(format!("This preset goes below the current minimum of {min}%. Choose another preset.").into());
                            return;
                        }
                        u.set_curved(f.curved);
                        u.set_speed(f.manual.max(min));
                        u.set_mode(f.mode);
                        u.set_sensor(f.gpu as i32);
                        u.set_points(model(f.points.map(|v| v.max(min)).to_vec()));
                    }
                }
                u.set_library(false);
                return;
            }
            3 => {
                let Some(i) = row else { return };
                let removed = self.c.saved.remove(i);
                if !self.store_profiles(u) {
                    self.c.saved.insert(i, removed);
                    return;
                }
                u.set_profile_feedback("Preset deleted.".into());
            }
            _ => return,
        }
        u.set_saved_details(model(
            self.c
                .saved
                .iter()
                .filter(|(_, p)| fits(p))
                .map(|(_, p)| describe(p).into())
                .collect(),
        ));
        u.set_saved_names(model(
            self.c
                .saved
                .iter()
                .filter(|(_, p)| fits(p))
                .map(|(n, _)| n.as_str().into())
                .collect(),
        ));
    }
}
