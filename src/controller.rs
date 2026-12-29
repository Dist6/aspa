use crate::{model::*, monitor::Monitor, *};
pub struct App {
    pub offer_restore: bool,
    pub draft: Option<crate::plans::Plan>,
    pub c: Config,
    pub profile: Profile,
    pub monitor: Monitor,
    pub elapsed: f64,
    pub writable: bool,
    pub tray: bool,
    pub preview: bool,
}
impl App {
    pub fn new(c: Config, writable: bool, preview: bool, tray: bool, demo: bool) -> Self {
        let mut monitor = Monitor::new(true);
        if !preview && !demo {
            monitor.switch(false)
        }
        let profile = c.profiles[c.active].clone();
        if preview {
            for i in 0..60 {
                monitor.regulate(i as f64, &profile);
                monitor.sample(i as f64)
            }
        }
        Self {
            offer_restore: !demo && !preview && c.last_ms7c56.is_some(),
            c,
            draft: None,
            writable,
            preview,
            tray,
            monitor,
            profile,
            elapsed: 60.,
        }
    }
    pub fn dirty(&self) -> bool {
        self.c.profiles[self.c.active] != self.profile
    }
    pub fn persist(&self, ui: &Aspa) {
        if !self.preview && (!self.writable || save(&Config::path(), &self.c).is_err()) {
            notice(
                ui,
                "Aspa couldn’t save your settings. Changes will last until you quit.",
            )
        }
    }
    pub fn sync(&mut self, ui: &Aspa) {
        self.prepare_profiles();
        let c = &self.c;
        self.sync_plan(ui);
        ui.set_active(c.active as i32);
        ui.set_startup(c.startup as i32);
        ui.set_dirty(self.dirty());
        ui.set_profiles(model(
            c.profiles.iter().map(|p| p.name.as_str().into()).collect(),
        ));
        ui.set_interval(c.interval as i32);
        ui.set_history(c.history as i32);
        ui.set_graphs(c.graphs);
        ui.set_click_graphs(c.click_graphs);
        ui.set_auto_updates(!c.disable_update_checks);
        ui.set_iris(c.iris);
        ui.set_fahrenheit(c.fahrenheit);
        ui.set_demo(self.monitor.demo);
        let toggle = |v| if v { "On" } else { "Off" };
        let tray = |v| if self.tray { toggle(v) } else { "Unavailable" };
        ui.set_options(model(
            [
                "English",
                if c.fahrenheit { "°F" } else { "°C" },
                toggle(c.launch),
                toggle(c.minimized),
                tray(c.minimize_tray),
                tray(c.close_tray),
                "",
                "",
                toggle(c.graphs),
                toggle(c.reduce),
                toggle(c.use_startup),
                toggle(self.profile.smooth),
                toggle(self.profile.hysteresis),
            ]
            .into_iter()
            .map(SharedString::from)
            .collect(),
        ));
        if self.monitor.demo {
            self.monitor.regulate(self.elapsed, &self.profile);
        }
        self.monitor.draw(ui, c, &self.profile);
    }
    pub fn option(&mut self, ui: &Aspa, i: i32, v: i32) {
        let c = &mut self.c;
        match i {
            14 => c.disable_update_checks ^= true,
            13 => c.iris = v == 1,
            1 => c.fahrenheit ^= true,
            2 => {
                if !self.preview && self.writable && windows::launch(!c.launch) {
                    c.launch ^= true
                } else {
                    notice(
                        ui,
                        "Windows couldn’t update the startup setting. Your previous choice is unchanged.",
                    )
                }
            }
            3 => c.minimized ^= true,
            4 => c.minimize_tray ^= true,
            5 => c.close_tray ^= true,
            6 => c.interval = v as usize,
            7 => c.history = v as usize,
            8 if (0..=2).contains(&v) => {
                c.graphs = v != 2;
                c.click_graphs = v == 1;
                ui.set_pinned(-1);
                ui.set_hovered(-1);
            }
            9 => c.reduce ^= true,
            10 => c.use_startup ^= true,
            11 | 12 if !self.monitor.demo => notice(ui, "Switch to demo to edit a profile."),
            11 => self.profile.smooth ^= true,
            12 => self.profile.hysteresis ^= true,
            _ => return,
        }
        self.persist(ui);
        self.sync(ui)
    }
    pub fn choose(&mut self, ui: &Aspa, id: usize) {
        if self.dirty() {
            ui.set_panel(2);
            notice(ui, "Save or discard edits first.");
            return;
        }
        if id >= self.c.profiles.len() {
            return;
        }
        self.c.active = id;
        self.profile = self.c.profiles[id].clone();
        if !self.monitor.demo {
            self.monitor.switch(true);
            self.monitor.sample(self.elapsed)
        }
        ui.set_panel(0);
        self.persist(ui);
        self.sync(ui)
    }
    pub fn check_calibration(&self, ui: &Aspa) -> bool {
        ui.set_blocker(-1);
        let reason = if let Some(v) = self.monitor.read_board() {
            if v[12] != 0 {
                "Wait for the previous test to finish, then try again.".to_string()
            } else if let Some(i) = self.monitor.physical.iter().position(|f| f.mode != 0) {
                ui.set_blocker(i as i32);
                let name = ui
                    .get_rows()
                    .row_data(i)
                    .map(|r| r.name.to_string())
                    .unwrap_or_else(|| "the active fan".into());
                format!("Set {name} to System before calibrating. Select Review fan, then Apply.")
            } else if v[7..10].contains(&1) {
                "Waiting for the motherboard to take over. Check fan modes if this continues."
                    .into()
            } else {
                match self.monitor.device.as_ref().and_then(gpu::Gpu::temperature){
                    Some(1..=64)=>String::new(),
                    Some(65..=129) if self.c.fahrenheit=>"Wait for the GPU to cool below 149°F before testing.".into(),
                    Some(65..=129)=>"Wait for the GPU to cool below 65°C before testing.".into(),
                    _=>"Aspa needs a GPU temperature reading for this test. Check the GPU connection.".into(),
                }
            }
        } else {
            "No motherboard reading. Open Settings → Hardware and check the connection.".into()
        };
        ui.set_blocked(reason.as_str().into());
        reason.is_empty()
    }
    pub fn action(&mut self, ui: &Aspa, id: i32, name: &str) {
        if id == 34 && ui.get_panel() == 22 && self.monitor.recovering() {
            self.monitor.cancel_recovery(ui);
            ui.set_panel(0);
            self.sync(ui);
            return;
        }
        if id == 33 && ui.get_panel() == 6 && ui.get_stage() == -2 && !self.monitor.demo {
            let id = ui.get_blocker();
            self.check_calibration(ui);
            if (0..=2).contains(&id) && ui.get_blocker() == id {
                self.edit(ui, id);
                if ui.get_panel() == 1 {
                    ui.set_mode(0);
                }
            }
            return;
        }
        if id == 32 {
            if ui.get_panel() != 8 {
                return;
            }
            if self.monitor.demo {
                for fan in &mut self.profile.fans {
                    fan.mode = 0;
                }
            } else if let Some(v) = self.monitor.read_board() {
                self.monitor.cancel_recovery(ui);
                self.monitor.sent = [None; 3];
                for (i, fan) in self.monitor.physical.iter_mut().enumerate() {
                    fan.mode = if v[7 + i] == 2 { -2 } else { 0 };
                }
                self.remember_fans(ui);
            }
            ui.set_panel(0);
            self.sync(ui);
            return;
        }
        if id == 29
            && !ui.get_planning()
            && ui.get_panel() == 1
            && !self.monitor.demo
            && matches!(ui.get_selected(), 1 | 2)
        {
            self.check_calibration(ui);
            ui.set_stage(-2);
            ui.set_panel(6);
            return;
        }
        if id == 30 || id == 31 {
            if id == 31 {
                self.monitor.calibrating = None;
                ui.set_panel(0);
                return;
            }
            let i = ui.get_selected() as usize;
            if self.monitor.demo
                || !matches!(i, 1 | 2)
                || ui.get_panel() != 6
                || self.monitor.calibrating.is_some()
            {
                return;
            }
            if ui.get_stage() != -2 || !self.check_calibration(ui) {
                return;
            }
            self.monitor.calibrating = Some(i);
            self.offer_restore = false;
            ui.set_result("".into());
            ui.set_stage(0);
            return;
        }
        if id == 20 && !self.monitor.demo {
            if self.monitor.board.as_ref().is_some_and(|b| b.failed)
                || self.monitor.observer.as_ref().is_some_and(|b| b.failed)
            {
                ui.set_delay_active(false);
                self.monitor.connect();
                ui.set_issue("".into());
                ui.set_failed(false);
            }
            return;
        }
        if self.dirty() && matches!(id, 0 | 2 | 3 | 4 | 8) {
            ui.set_panel(2);
            notice(ui, "Save or discard edits first.");
            return;
        }
        match id {
            0..=3 | 9 if id != 9 || self.c.active < 4 => {
                ui.set_operation(id);
                ui.set_draft_name(match id {
                    0 => "".into(),
                    2 | 3 => self.profile.name.as_str().into(),
                    _ => format!("{} copy", self.profile.name).into(),
                });
                ui.set_panel(4);
                return;
            }
            4 | 5 => {
                let Some(path) = windows::file(id == 5) else {
                    return;
                };
                if id == 5 {
                    if path
                        .extension()
                        .is_none_or(|s| !s.eq_ignore_ascii_case("json"))
                        || path.file_name() == Config::path().file_name()
                        || save(&path, &self.profile).is_err()
                    {
                        notice(ui, "Choose a writable profile .json file.")
                    } else {
                        notice(ui, "Profile exported.")
                    }
                    return;
                }
                let Ok(mut p) = read_json::<Profile>(&path) else {
                    notice(ui, "Invalid profile file.");
                    return;
                };
                if !p.valid() {
                    notice(ui, "Invalid profile values.");
                    return;
                }
                if !self.c.unique(&p.name, None) {
                    let mut n = 1;
                    loop {
                        let name = format!("Imported {n}");
                        if self.c.unique(&name, None) {
                            p.name = name;
                            break;
                        }
                        n += 1
                    }
                }
                self.c.active = self.c.profiles.len();
                self.c.profiles.push(p);
            }
            6 => {
                self.c.startup = self.c.active;
                self.c.use_startup = true;
                notice(ui, "Startup profile selected.");
                self.persist(ui);
                self.sync(ui);
                return;
            }
            7 => {}
            9 => self.c.profiles[self.c.active] = self.profile.clone(),
            13 => self.c.delete(),
            10 | 11 | 12 | 19 => {
                let name = name.trim();
                if !self.c.unique(name, (id == 12).then_some(self.c.active)) {
                    notice(ui, "Use a unique name with 1–24 characters.");
                    return;
                }
                let mut p = if id == 10 {
                    self.c.profiles[0].clone()
                } else {
                    self.profile.clone()
                };
                p.name = name.into();
                if id == 12 {
                    self.c.profiles[self.c.active] = p
                } else {
                    self.c.active = self.c.profiles.len();
                    self.c.profiles.push(p)
                }
            }
            _ => return,
        }
        self.profile = self.c.profiles[self.c.active].clone();
        ui.set_panel(2);
        self.persist(ui);
        self.sync(ui)
    }
    pub fn edit(&self, ui: &Aspa, i: i32) {
        if self.monitor.recovering() && (0..=2).contains(&i) {
            ui.set_panel(22);
            return;
        }
        let f = if self.monitor.demo {
            &self.profile.fans[i as usize]
        } else {
            if !(0..=2).contains(&i) || self.monitor.read_board().is_none() {
                if ui
                    .get_rows()
                    .row_data(i as usize)
                    .is_some_and(|r| r.mode == "Device")
                {
                    let range = self
                        .monitor
                        .device
                        .as_ref()
                        .and_then(|g| g.limits)
                        .map_or_else(
                            || "Unavailable".to_owned(),
                            |(lo, hi)| format!("{lo}–{hi}%"),
                        );
                    ui.set_gpu_range(range.into());
                    ui.set_selected(i);
                    ui.set_panel(5);
                }
                return;
            }
            &self.monitor.physical[i as usize]
        };
        if let Some(r) = ui.get_rows().row_data(i as usize) {
            ui.set_current(r.level.trim_end_matches('%').parse().unwrap_or(-1));
        }
        ui.set_selected(i);
        ui.set_floor_pct(
            self.monitor
                .read_board()
                .filter(|_| i > 0)
                .map_or(40, |v| v[9 + i as usize].clamp(25, 40)),
        );
        let existing = !self.monitor.demo
            && self
                .monitor
                .read_board()
                .is_some_and(|v| v[7 + i as usize] == 2);
        ui.set_mode(if existing { 1 } else { f.mode.max(0) });
        ui.set_speed(if !self.monitor.demo && (f.mode <= 0 || existing) {
            ui.get_current().clamp(ui.get_minimum(), 100)
        } else {
            f.manual
        });
        ui.set_curved(f.curved);
        ui.set_sensor(f.gpu as i32);
        ui.set_points(model(f.points.map(|n| n.max(ui.get_minimum())).to_vec()));
        ui.set_panel(1)
    }
    pub fn apply(&mut self, ui: &Aspa) {
        if self.monitor.recovering()
            || ui.get_planning()
            || ui.get_panel() != 1
            || (ui.get_mode() == 1 && !(ui.get_minimum()..=100).contains(&ui.get_speed()))
        {
            return;
        }
        let i = ui.get_selected() as usize;
        let existing = self
            .monitor
            .read_board()
            .is_some_and(|v| i < 3 && v[7 + i] == 2);
        let f = if self.monitor.demo {
            &mut self.profile.fans[i]
        } else {
            if self.monitor.read_board().is_none() || i > 2 {
                return;
            }
            if ui.get_mode() == 2
                && ui.get_sensor() == 1
                && self
                    .monitor
                    .device
                    .as_ref()
                    .and_then(gpu::Gpu::temperature)
                    .is_none()
            {
                ui.set_tip("GPU temperature is unavailable. Choose CPU as the source or try again when the GPU is connected.".into());
                return;
            }
            self.monitor.sent[i] = (ui.get_mode() == 1).then(Instant::now);
            &mut self.monitor.physical[i]
        };
        f.mode = if ui.get_mode() == 0 && existing {
            -2
        } else {
            ui.get_mode()
        };
        f.curved = ui.get_curved();
        f.manual = ui.get_speed().clamp(ui.get_minimum(), 100);
        f.gpu = ui.get_sensor() == 1 && (self.monitor.demo || i != 0);
        f.points = std::array::from_fn(|i| ui.get_points().row_data(i).unwrap());
        if !self.monitor.demo {
            self.remember_fans(ui);
        }
        ui.set_panel(0);
        self.sync(ui)
    }
}
