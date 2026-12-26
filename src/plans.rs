//! Whole-machine profiles. A draft never enters the polling loop before Apply all.
use crate::{
    model::{Fan, valid_name},
    *,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    pub fans: Vec<Fan>,
}
const NAMES: [&str; 3] = ["Quiet", "Balanced", "Performance"];
fn defaults(demo: bool) -> Vec<Plan> {
    (0..3)
        .map(|p| Plan {
            name: NAMES[p].into(),
            fans: (0..if demo { 5 } else { 3 })
                .map(|i| {
                    let points = if i == 0 {
                        [[60, 60, 100, 100], [60, 72, 100, 100], [70, 85, 100, 100]][p]
                    } else {
                        [[40, 40, 65, 100], [40, 55, 80, 100], [55, 75, 95, 100]][p]
                    };
                    Fan {
                        mode: 2,
                        points,
                        manual: points[1],
                        gpu: demo && i == 4,
                        curved: true,
                    }
                })
                .collect(),
        })
        .collect()
}
pub fn valid_bank(bank: &[Plan], demo: bool) -> bool {
    bank.is_empty()
        || bank.len() >= 3
            && bank.iter().enumerate().all(|(i, p)| {
                valid_name(&p.name)
                    && (i >= 3 || p.name == NAMES[i])
                    && p.fans.len() == if demo { 5 } else { 3 }
                    && p.fans.iter().enumerate().all(|(i, f)| {
                        let min = if demo {
                            0
                        } else if i == 0 {
                            60
                        } else {
                            25
                        };
                        f.valid()
                            && (demo || i != 0 || !f.gpu)
                            && f.points[0] >= min
                            && f.manual >= min
                    })
            })
}
fn details(f: &Fan) -> String {
    match f.mode {
        1 => format!("Manual  ·  {}%", f.manual),
        2 => format!(
            "{} curve  ·  {}–{}%",
            if f.gpu { "GPU" } else { "CPU" },
            f.points[0],
            f.points[3]
        ),
        _ => "System".into(),
    }
}
impl App {
    pub fn sync_plan(&self, u: &Aspa) {
        let bank = &self.c.banks[self.monitor.demo as usize];
        u.set_plan_names(model(bank.iter().map(|p| p.name.as_str().into()).collect()));
        let current: &[Fan] = if self.monitor.demo {
            &self.profile.fans
        } else {
            &self.monitor.physical
        };
        u.set_applied_name(
            bank.iter()
                .find(|p| p.fans == current)
                .map_or("", |p| &p.name)
                .into(),
        );
    }
    fn show_plan(&self, u: &Aspa) {
        if let Some(p) = &self.draft {
            u.set_plan_title(p.name.as_str().into());
            u.set_plan_details(model(p.fans.iter().map(|f| details(f).into()).collect()));
            u.set_plan_dirty(
                self.c.banks[self.monitor.demo as usize].get(u.get_plan_index() as usize)
                    != Some(p),
            );
            u.set_panel(16);
        }
    }
    fn save_plan(&mut self, u: &Aspa, copy: bool) -> bool {
        let Some(mut draft) = self.draft.clone() else {
            return false;
        };
        let bank = &mut self.c.banks[self.monitor.demo as usize];
        let index = u.get_plan_index() as usize;
        if index >= bank.len() {
            return false;
        }
        if copy {
            let name = u.get_plan_name().trim().to_owned();
            if !valid_name(&name)
                || bank
                    .iter()
                    .any(|p| p.name.to_lowercase() == name.to_lowercase())
            {
                u.set_tip("Choose a unique name with 1–24 characters.".into());
                return false;
            }
            draft.name = name;
        }
        let old = if copy {
            bank.push(draft.clone());
            None
        } else {
            Some(std::mem::replace(&mut bank[index], draft.clone()))
        };
        if !self.preview && (!self.writable || model::save(&Config::path(), &self.c).is_err()) {
            let bank = &mut self.c.banks[self.monitor.demo as usize];
            if let Some(old) = old {
                bank[index] = old;
            } else {
                bank.pop();
            }
            u.set_tip("Couldn’t save the profile. Check folder access and free space.".into());
            return false;
        }
        if copy {
            u.set_plan_index(self.c.banks[self.monitor.demo as usize].len() as i32 - 1);
        }
        self.draft = Some(draft);
        self.sync_plan(u);
        self.show_plan(u);
        true
    }
    pub fn plan(&mut self, u: &Aspa, op: i32, n: i32) {
        let demo = self.monitor.demo;
        if !demo
            && (self.monitor.read_board().is_none()
                || self.monitor.calibrating.is_some()
                || !u.get_connected())
        {
            return;
        }
        let bank = &mut self.c.banks[demo as usize];
        let i = n as usize;
        match op {
            0 => {
                if bank.is_empty() {
                    *bank = defaults(demo);
                }
                self.draft = None;
                u.set_planning(false);
                u.set_pending(-1);
                self.sync_plan(u);
                u.set_panel(15);
            }
            1 if u.get_panel() == 15 => {
                let Some(p) = bank.get(i) else { return };
                self.draft = Some(p.clone());
                u.set_plan_index(n);
                self.show_plan(u)
            }
            2 if u.get_panel() == 16 => {
                let Some(f) = self.draft.as_ref().and_then(|d| d.fans.get(i)) else {
                    return;
                };
                self.edit(u, n);
                if u.get_panel() != 1 {
                    return;
                }
                u.set_planning(true);
                u.set_mode(f.mode);
                u.set_sensor(f.gpu as i32);
                u.set_curved(f.curved);
                u.set_speed(f.manual.max(u.get_minimum()));
                u.set_points(model(f.points.map(|v| v.max(u.get_minimum())).to_vec()));
            }
            3 if u.get_panel() == 1 && u.get_planning() => {
                let i = u.get_selected() as usize;
                let Some(f) = self.draft.as_mut().and_then(|p| p.fans.get_mut(i)) else {
                    return;
                };
                let next = Fan {
                    mode: u.get_mode(),
                    manual: u.get_speed().clamp(u.get_minimum(), 100),
                    gpu: u.get_sensor() == 1 && (demo || i != 0),
                    curved: u.get_curved(),
                    points: std::array::from_fn(|k| u.get_points().row_data(k).unwrap_or(-1)),
                };
                if !next.valid() {
                    return;
                }
                *f = next;
                u.set_planning(false);
                self.show_plan(u);
            }
            4 if u.get_panel() == 16 => {
                self.save_plan(u, false);
            }
            5 if u.get_panel() == 17 => {
                self.save_plan(u, true);
            }
            6 | 7 if (op == 6 && u.get_panel() == 16) || (op == 7 && u.get_panel() == 18) => {
                let Some(p) = self.draft.clone() else { return };
                if !demo {
                    let Some(v) = self.monitor.read_board() else {
                        return;
                    };
                    if !self.monitor.can_apply_plan() || v[12] != 0 || !(1..75).contains(&v[0]) {
                        u.set_tip(
                            "Wait for healthy sensor readings before applying a profile.".into(),
                        );
                        return;
                    }
                    let mut low = false;
                    for (j, f) in p.fans.iter().enumerate() {
                        let min = if j == 0 { 60 } else { v[9 + j].clamp(25, 40) };
                        let duty = match f.mode {
                            1 => f.manual,
                            2 => f.points[0],
                            _ => 100,
                        };
                        if duty < min {
                            u.set_tip(format!("Fan {} needs at least {min}%. Edit this fan or calibrate it first.",j+1).into());
                            return;
                        }
                        if f.mode == 2
                            && f.gpu
                            && !self
                                .monitor
                                .device
                                .as_ref()
                                .and_then(gpu::Gpu::temperature)
                                .is_some_and(|t| (1..130).contains(&t))
                        {
                            u.set_tip(
                                "GPU temperature is unavailable. Select CPU or reconnect the GPU."
                                    .into(),
                            );
                            return;
                        }
                        low |= duty < 40;
                    }
                    if low && op != 7 {
                        u.set_panel(18);
                        return;
                    }
                }
                if u.get_plan_dirty() && !self.save_plan(u, false) {
                    return;
                }
                if demo {
                    self.profile.fans.clone_from_slice(&p.fans);
                } else if let Some(v) = self.monitor.read_board() {
                    self.monitor.physical.clone_from_slice(&p.fans);
                    for (j, f) in self.monitor.physical.iter_mut().enumerate() {
                        if f.mode == 0 && v[7 + j] == 2 {
                            f.mode = -2
                        }
                        self.monitor.sent[j] = (f.mode == 1).then(Instant::now);
                    }
                }
                u.set_panel(0);
                self.draft = None;
                self.sync(u);
            }
            8 if u.get_panel() == 19 => {
                let index = u.get_plan_index() as usize;
                if index >= bank.len() {
                    return;
                }
                let old = if index < 3 {
                    Some(std::mem::replace(
                        &mut bank[index],
                        defaults(demo).remove(index),
                    ))
                } else {
                    Some(bank.remove(index))
                };
                if !self.preview
                    && (!self.writable || model::save(&Config::path(), &self.c).is_err())
                {
                    let bank = &mut self.c.banks[demo as usize];
                    if index < 3 {
                        bank[index] = old.unwrap()
                    } else {
                        bank.insert(index, old.unwrap())
                    }
                    u.set_tip("Couldn’t save changes to profiles.".into());
                    return;
                }
                self.plan(u, 0, 0)
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn banks_are_separate_and_safe() {
        let mut b = defaults(false);
        assert!(valid_bank(&b, false));
        assert!(!valid_bank(&b, true));
        assert!(valid_bank(&defaults(true), true));
        b[1].fans[0].gpu = true;
        assert!(!valid_bank(&b, false));
        b[1].fans[0].gpu = false;
        b[2].fans[2].points[0] = 0;
        assert!(!valid_bank(&b, false));
    }
}
