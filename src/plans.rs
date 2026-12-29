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
// A starter copy, not a fourth reserved slot. It can be edited or deleted
// just like any custom profile. Existing banks keep their names and indices.
fn gaming(demo: bool) -> Plan {
    let mut plan = defaults(demo).remove(1);
    plan.name = "Gaming".into();
    for fan in &mut plan.fans[1..] {
        fan.gpu = true;
        fan.points = [40, 55, 85, 100];
    }
    plan
}
fn seed_profiles(c: &mut Config, demo: bool) {
    let slot = demo as usize;
    let bank = &mut c.banks[slot];
    if bank.is_empty() {
        *bank = defaults(demo);
    }
    if !c.gaming_seeded[slot] {
        if !bank
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case("Gaming"))
        {
            bank.push(gaming(demo));
        }
        c.gaming_seeded[slot] = true;
    }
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
fn summary(fans: &[Fan]) -> String {
    let mut counts = [0; 3];
    for f in fans {
        counts[f.mode as usize] += 1;
    }
    let mut parts = Vec::with_capacity(3);
    if counts[0] > 0 {
        parts.push(format!("{} system", counts[0]));
    }
    if counts[1] > 0 {
        parts.push(format!("{} manual", counts[1]));
    }
    if counts[2] > 0 {
        parts.push(format!(
            "{} curve{}",
            counts[2],
            if counts[2] == 1 { "" } else { "s" }
        ));
    }
    parts.join("  ·  ")
}
// Compare only properties used by the selected control mode. An old manual
// value cannot make an otherwise identical curve look like a different plan.
fn same_controls(a: &[Fan], b: &[Fan]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.mode == b.mode
                && match a.mode {
                    0 => true,
                    1 => a.manual == b.manual,
                    2 => a.gpu == b.gpu && a.points == b.points && a.curved == b.curved,
                    _ => false,
                }
        })
}

impl App {
    pub fn prepare_profiles(&mut self) {
        if self.monitor.demo || self.monitor.board.is_some() {
            seed_profiles(&mut self.c, self.monitor.demo);
        }
    }
    // The tray is a shortcut to the same review screen as Profiles. In
    // particular it must never use the legacy demo selector in a live session.
    pub fn tray_profile(&mut self, u: &Aspa, index: usize) {
        if !matches!(u.get_panel(), 0 | 3 | 9 | 15 | 20)
            || u.get_pending() >= 0
            || u.get_naming() >= 0
            || u.get_library()
            || u.get_planning()
            || u.get_comparing()
            || !u.get_tip().is_empty()
            || !u.get_loading().is_empty()
        {
            return;
        }
        if self.monitor.demo {
            if index == windows::MORE_PROFILES {
                u.set_panel(2);
            } else {
                self.choose(u, index);
            }
            return;
        }
        if !u.get_connected()
            || self.monitor.calibrating.is_some()
            || !self.monitor.can_apply_plan()
        {
            notice(u, "Wait for steady fan readings before choosing a profile.");
            return;
        }
        if index != windows::MORE_PROFILES && index >= self.c.banks[0].len() {
            return;
        }
        u.set_pinned(-1);
        u.set_hovered(-1);
        self.plan(u, 0, 0);
        if index != windows::MORE_PROFILES {
            self.plan(u, 1, index as i32);
        }
    }
    pub fn remember_fans(&mut self, u: &Aspa) {
        self.offer_restore = false;
        let mut fans = self.monitor.physical.clone();
        // An explicit release of a pre-existing manual channel is a one-shot
        // command. Never persist it or replay it on a later launch.
        for fan in &mut fans {
            if fan.mode < 0 {
                fan.mode = 0;
            }
        }
        let saved = fans.iter().any(|f| f.mode > 0).then_some(fans);
        if self.c.last_ms7c56 != saved {
            self.c.last_ms7c56 = saved;
            self.persist(u);
        }
    }
    pub fn show_restore(&mut self, u: &Aspa) {
        self.offer_restore = false;
        if self.monitor.demo || self.monitor.read_board().is_none() {
            return;
        }
        let Some(saved) = &self.c.last_ms7c56 else {
            return;
        };
        u.set_plan_details(model(saved.iter().map(|f| details(f).into()).collect()));
        u.set_panel(23);
    }
    pub fn sync_plan(&self, u: &Aspa) {
        u.set_has_last(
            !self.monitor.demo
                && self.c.last_ms7c56.is_some()
                && self.monitor.physical.iter().all(|f| f.mode == 0),
        );
        let bank = &self.c.banks[self.monitor.demo as usize];
        if self.tray {
            if self.monitor.demo {
                windows::profiles(true, self.c.profiles.iter().map(|p| p.name.as_str()));
            } else if self.monitor.board.is_some() {
                windows::profiles(false, bank.iter().map(|p| p.name.as_str()));
            } else {
                windows::profiles(false, std::iter::empty());
            }
        }
        u.set_plan_names(model(bank.iter().map(|p| p.name.as_str().into()).collect()));
        let current: &[Fan] = if self.monitor.demo {
            &self.profile.fans
        } else {
            &self.monitor.physical
        };
        let preferred = u.get_applied_name();
        let mut matching = bank.iter().filter(|p| same_controls(&p.fans, current));
        let chosen = matching
            .clone()
            .find(|p| preferred == p.name.as_str())
            .or_else(|| matching.next());
        u.set_applied_name(chosen.map_or("", |p| &p.name).into());
    }
    fn show_profiles(&self, u: &Aspa) {
        self.sync_plan(u);
        let bank = &self.c.banks[self.monitor.demo as usize];
        let base = defaults(self.monitor.demo);
        let descriptions = ["Less fan noise", "Everyday use", "Extra cooling under load"];
        u.set_plan_summaries(model(
            bank.iter()
                .enumerate()
                .map(|(i, p)| {
                    if base.get(i).is_some_and(|b| same_controls(&p.fans, &b.fans)) {
                        descriptions[i].into()
                    } else if p.name == "Gaming"
                        && same_controls(&p.fans, &gaming(self.monitor.demo).fans)
                    {
                        "Case fans follow GPU temperature".into()
                    } else {
                        summary(&p.fans).into()
                    }
                })
                .collect(),
        ));
        u.set_panel(15);
    }
    fn show_plan(&self, u: &Aspa) {
        if let Some(p) = &self.draft {
            u.set_plan_uses_gpu(!self.monitor.demo && p.fans.iter().any(|f| f.mode == 2 && f.gpu));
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
        let saving_current = copy && u.get_plan_index() == -1;
        if index >= bank.len() && !saving_current {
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
        if saving_current {
            u.set_applied_name(draft.name.as_str().into());
            self.draft = None;
            self.show_profiles(u);
            return true;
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
        if op == 9 && !demo && u.get_panel() == 15 {
            self.show_restore(u);
            return;
        }
        if op == 0 {
            self.prepare_profiles();
        }
        let bank = &mut self.c.banks[demo as usize];
        let i = n as usize;
        match op {
            0 => {
                self.draft = None;
                u.set_planning(false);
                u.set_pending(-1);
                self.show_profiles(u);
            }
            11 if u.get_panel() == 15 => {
                // Capture settings, never the live RPM/duty or someone else's
                // manual channels. Saving a snapshot never enters the poll loop.
                let fans = if demo {
                    self.profile.fans.to_vec()
                } else {
                    if !self.monitor.can_apply_plan()
                        || self.monitor.physical.iter().any(|f| f.mode < 0)
                        || self
                            .monitor
                            .read_board()
                            .is_none_or(|v| v[12] != 0 || v[7..10].contains(&2))
                    {
                        u.set_tip("Wait for stable readings. Only fans controlled by Aspa or the motherboard can be saved.".into());
                        return;
                    }
                    self.monitor.physical.to_vec()
                };
                self.draft = Some(Plan {
                    name: String::new(),
                    fans,
                });
                u.set_plan_index(-1);
                u.set_plan_name("".into());
                u.set_panel(17);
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
            6 | 7 | 10
                if (op == 6 && u.get_panel() == 16)
                    || (op == 7 && u.get_panel() == 18)
                    || (op == 10 && !demo && u.get_panel() == 23) =>
            {
                let p = if op == 10 {
                    let Some(fans) = &self.c.last_ms7c56 else {
                        return;
                    };
                    Plan {
                        name: String::new(),
                        fans: fans.to_vec(),
                    }
                } else {
                    let Some(p) = self.draft.clone() else { return };
                    p
                };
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
                    if op == 10
                        && (v[7..10].iter().any(|&mode| mode != 0)
                            || self.monitor.physical.iter().any(|f| f.mode != 0)
                            || v[0] >= 70
                            || (0..3)
                                .any(|j| v[1 + j * 2] < 250 || !(1..=100).contains(&v[2 + j * 2])))
                    {
                        u.set_tip("Restore needs stable readings and all three fans in System mode. Check fan speeds first.".into());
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
                            let name = u
                                .get_rows()
                                .row_data(j)
                                .map(|r| r.name.to_string())
                                .unwrap_or_else(|| format!("Fan {}", j + 1));
                            u.set_tip(format!("{name} needs at least {min}%. Edit this fan or calibrate it first.").into());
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
                    if low && op == 10 {
                        u.set_tip("These settings use speeds below 40%. Review and apply those speeds individually after calibration.".into());
                        return;
                    }
                    if low && op != 7 {
                        u.set_panel(18);
                        return;
                    }
                }
                if op != 10 && u.get_plan_dirty() && !self.save_plan(u, false) {
                    return;
                }
                u.set_applied_name(p.name.as_str().into());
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
                    self.remember_fans(u);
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
    fn gaming_seed_is_safe_independent_and_deletable() {
        let mut c = Config::default();
        for demo in [false, true] {
            let slot = demo as usize;
            seed_profiles(&mut c, demo);
            assert!(valid_bank(&c.banks[slot], demo));
            assert_eq!(c.banks[slot].len(), 4);
            let p = c.banks[slot].pop().unwrap();
            assert_eq!(p.name, "Gaming");
            assert!(!p.fans[0].gpu);
            assert!(
                p.fans[1..]
                    .iter()
                    .all(|f| f.gpu && f.mode == 2 && f.points[0] >= 40)
            );
            let mut loaded: Config =
                serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
            seed_profiles(&mut loaded, demo);
            assert!(loaded.banks[slot] == defaults(demo));
        }
    }
    #[test]
    fn migration_keeps_custom_gaming_and_old_order() {
        let mut c = Config::default();
        let mut custom = defaults(false).remove(0);
        custom.name = "GAMING".into();
        c.banks[0] = defaults(false);
        c.banks[0][0].fans[1].manual = 61;
        c.banks[0].push(custom);
        let mut json = serde_json::to_value(&c).unwrap();
        json.as_object_mut().unwrap().remove("gaming_seeded");
        let mut old: Config = serde_json::from_value(json).unwrap();
        seed_profiles(&mut old, false);
        assert!(old.banks == c.banks);
        assert_eq!(old.gaming_seeded, [true, false]);
    }
    #[test]
    fn custom_profile_summary_counts_actual_modes() {
        let mut p = defaults(false).remove(0);
        assert_eq!(summary(&p.fans), "3 curves");
        p.fans[1].mode = 1;
        p.fans[2].mode = 0;
        assert_eq!(summary(&p.fans), "1 system  ·  1 manual  ·  1 curve");
    }
    #[test]
    fn matching_ignores_inactive_settings_only() {
        let a = defaults(false).remove(0).fans;
        let mut b = a.clone();
        b[1].manual += 1;
        assert!(same_controls(&a, &b));
        b[1].gpu = true;
        assert!(!same_controls(&a, &b));
        b[1].mode = 1;
        let mut manual = b.clone();
        manual[1].curved = false;
        assert!(same_controls(&manual, &b));
        manual[1].manual += 1;
        assert!(!same_controls(&manual, &b));
        manual[1].mode = 0;
        b[1].mode = 0;
        assert!(same_controls(&manual, &b));
        assert!(!same_controls(&manual, &b[..2]));
    }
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
