use crate::{gpu::Gpu, model::*, *};
use slint::ModelExt;
use std::{collections::VecDeque, fmt::Write};
pub const PERIOD: [u64; 4] = [500, 1000, 2000, 5000];
pub const SPAN: [u64; 4] = [30, 60, 120, 300];
// Preserve delegate identity during polling so Slint keeps pointer capture and focus.
fn update_rows<T: Clone + PartialEq + 'static>(
    old: ModelRc<T>,
    next: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if old.row_count() != next.len() {
        set(model(next));
        return;
    }
    for (i, row) in next.into_iter().enumerate() {
        if old.row_data(i).as_ref() != Some(&row) {
            old.set_row_data(i, row);
        }
    }
}
const STEPS: usize = 60;
const BOARD_FANS: [&str; 3] = ["CPU fan", "Rear exhaust", "Front intake"];
const CHANNELS: [usize; 3] = [0, 2, 3];
// Only the helper can report a physical control fault. A missing measurement,
// a zero-RPM GPU or a fan parked by the firmware is not a stall indication.
fn rpm_warning_index(issue: &str) -> Option<usize> {
    let channel = issue.strip_prefix("No RPM on channel ")?;
    match channel {
        "0" => Some(0),
        "2" => Some(1),
        "3" => Some(2),
        _ => None,
    }
}
fn rpm_warning(name: &str, mode: i32) -> (String, bool) {
    if matches!(mode, 1 | 2) {
        // The helper uses the same message for missing readings and for
        // speeds below 250 RPM. Do not claim that a fan physically stopped.
        (
            format!(
                "{name} · No RPM signal or speed too low. Check that the fan spins before applying again."
            ),
            true,
        )
    } else {
        (
            format!("{name} · No RPM signal. Check the fan and its connection before applying."),
            false,
        )
    }
}
fn board_name(ui: &Aspa, index: usize) -> SharedString {
    ui.get_rows()
        .row_data(index)
        .filter(|row| !row.name.is_empty() && !matches!(row.mode.as_str(), "Device" | "Read only"))
        .map(|row| row.name)
        .unwrap_or_else(|| BOARD_FANS[index].into())
}
fn board_diagnostics(v: board::Reading, age: u128, recovering: bool) -> String {
    let status = if recovering { "Paused" } else { "Connected" };
    let mut text = format!("{status} · Sample age {age} ms");
    for (i, name) in ["CPU", "Rear", "Front"].iter().enumerate() {
        let _ = write!(text, "\n{name} ({})   ", CHANNELS[i]);
        let rpm = v[1 + 2 * i];
        let pct = v[2 + 2 * i];
        if rpm >= 0 {
            let _ = write!(text, "{rpm} rpm");
        } else {
            text.push('—');
        }
        if (0..=100).contains(&pct) {
            let _ = write!(text, "   {pct}%");
        } else {
            text.push_str("   —");
        }
        text.push_str(match v[7 + i] {
            0 => "   System",
            1 => "   Aspa",
            2 => "   Manual",
            _ => "   —",
        });
    }
    text
}
type Plot = [Option<f32>; STEPS + 1];
type CursorSample = Option<(f64, i32)>;
fn cursor_labels(
    labels: Vec<CursorSample>,
    format_value: impl Fn(Option<i32>) -> SharedString + 'static,
) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(labels).map(move |entry| match entry {
        Some((stamp, reading)) => slint::format!("{} · -{stamp:.0}s", format_value(Some(reading))),
        None => SharedString::from("—"),
    }))
}
// Keep the last requested duty separate from the measured duty while the bridge responds.
fn awaiting(sent: Option<Instant>, requested: i32, actual: i32, manual: bool) -> bool {
    sent.is_some_and(|at| at.elapsed() < Duration::from_secs(3))
        && !(manual && (requested - actual).abs() <= 1 && actual >= 0)
}
fn render_plot(trace: &mut Trace, plot: &Plot) {
    let mut line = String::with_capacity(if plot.iter().any(Option::is_some) {
        plot.len() * 30
    } else {
        0
    });
    let mut last = None;
    for (i, &v) in plot.iter().enumerate() {
        let Some(y) = v else {
            last = None;
            continue;
        };
        let x = 2. + 264. * i as f32 / STEPS as f32;
        if let Some((px, py)) = last {
            let mid = (px + x) * 0.5;
            let _ = write!(line, " Q{px:.2} {py:.2} {mid:.2} {:.2}", (y + py) * 0.5);
        } else {
            let _ = write!(line, "M{x:.2} {y:.2}");
        }
        if i == STEPS || plot[i + 1].is_none() {
            let _ = write!(line, " L{x:.2} {y:.2} ");
        }
        last = Some((x, y));
    }
    trace.line = line.into();
    trace.end = plot[STEPS].unwrap_or(-1.);
}
pub struct Monitor {
    pub calibrating: Option<usize>,
    last_event: f64,
    activity: String,
    plot: std::cell::Cell<Option<[Plot; 2]>>,
    graph_options: std::cell::Cell<Option<(usize, bool, bool)>>,
    transition: Rc<Timer>,
    pub observer: Option<observer::Observer>,
    pub board: Option<board::Board>,
    restarting: bool,
    retry_gpu: f64,
    recovery: board::Recovery,
    idle_delay: Option<board::Recovery>,
    rpm_alert: Option<usize>,
    pub sent: [Option<Instant>; 3],
    pub physical: [Fan; 3],
    pub device: Option<Gpu>,
    rpms: VecDeque<(f64, [Option<i32>; 5])>,
    samples: VecDeque<(f64, [Option<i32>; 2])>,
    pub demo: bool,
    response: [Response; 5],
    pub control: [i32; 5],
}
fn row(name: &str, rpm: Option<i32>, mode: &str, pct: Option<i32>) -> Row {
    Row {
        name: name.into(),
        rpm: rpm.map_or_else(
            || "— rpm".into(),
            |v| {
                if v >= 1000 {
                    slint::format!("{},{:03} rpm", v / 1000, v % 1000)
                } else {
                    slint::format!("{v} rpm")
                }
            },
        ),
        applying: false,
        target: 0,
        floor: 0,
        pct: pct.unwrap_or(0),
        mode: mode.into(),
        level: pct.map_or_else(|| "—".into(), |v| slint::format!("{v}%")),
    }
}
pub(crate) fn calibration_result(stage: i32, stable: i32, floor: i32) -> (String, String) {
    if stable == 0 {
        return (
            "No stable speed confirmed".into(),
            format!(
                "The fan did not hold steady at 40%. The minimum is {floor}%. Check that the fan is spinning before trying again."
            ),
        );
    }
    let why = if stage == 7 {
        format!(
            "Stable at {stable}%. At {}%, RPM was too low or uneven.",
            stable - 5
        )
    } else {
        format!("Stable down to {stable}%. All five steps passed.")
    };
    let margin = if floor > stable {
        " Aspa added 5 points for safety."
    } else {
        ""
    };
    (
        if stage == 7 {
            format!("Minimum found · {floor}%")
        } else {
            format!("Calibration complete · {floor}% minimum")
        },
        format!("{why}{margin} This limit applies only to this session."),
    )
}
fn can_resume(f: &Fan) -> bool {
    match f.mode {
        1 => (40..=100).contains(&f.manual),
        2 => f.points.iter().all(|p| (40..=100).contains(p)),
        _ => false,
    }
}
fn temp_jump(seconds: f64, old: i32, new: i32) -> bool {
    seconds > 0. && seconds <= 6. && (old - new).abs() >= 8
}
fn temperature(v: Option<i32>, f: bool) -> SharedString {
    match v {
        None => "—".into(),
        Some(t) if f => slint::format!("{}°F", (t * 9 + 2) / 5 + 32),
        Some(t) => slint::format!("{t}°C"),
    }
}
impl Monitor {
    pub fn new(demo: bool) -> Self {
        Self {
            demo,
            calibrating: None,
            last_event: -60.,
            activity: String::new(),
            plot: Default::default(),
            graph_options: Default::default(),
            transition: Rc::new(Timer::default()),
            board: None,
            observer: None,
            restarting: false,
            retry_gpu: 0.,
            recovery: Default::default(),
            idle_delay: None,
            rpm_alert: None,
            sent: [None; 3],
            physical: std::array::from_fn(|i| Fan {
                mode: 0,
                manual: 60,
                gpu: false,
                curved: true,
                points: if i == 0 {
                    [60, 65, 100, 100]
                } else {
                    [40, 55, 80, 100]
                },
            }),
            device: None,
            rpms: VecDeque::new(),
            samples: VecDeque::new(),
            response: Default::default(),
            control: [0; 5],
        }
    }
    pub fn switch(&mut self, demo: bool) {
        let session = self.board.take();
        *self = Self::new(demo);
        self.board = session;
        if !demo {
            if self.board.is_none() {
                self.connect();
            }
        }
    }
    pub fn connect(&mut self) {
        if self.demo {
            return;
        }
        self.sent = [None; 3];
        self.rpm_alert = None;
        self.idle_delay = None;
        self.observer = None;
        self.recovery = Default::default();
        self.calibrating = None;
        for fan in &mut self.physical {
            fan.mode = 0
        }
        if observer::validated_board() {
            self.board = Some(board::Board::connect());
        } else {
            self.board = None;
            self.observer = Some(observer::Observer::start());
        }
    }
    pub fn can_apply_plan(&self) -> bool {
        !self.restarting
            && self.recovery.started.is_none()
            && self
                .board
                .as_ref()
                .is_some_and(board::Board::ready_for_plan)
    }
    pub fn read_board(&self) -> Option<board::Reading> {
        if self.demo {
            return None;
        }
        self.board.as_ref()?.reading
    }
    pub fn fan_alert(&self) -> bool {
        self.rpm_alert.is_some()
    }
    /// A local snapshot for the diagnostics panel. Never query a device here.
    pub fn diagnostics(&self) -> String {
        if self.demo {
            return "Demo · Simulated readings".into();
        }
        let Some(board) = self.board.as_ref() else {
            return "Read only · No control channels".into();
        };
        if board.failed {
            return "Disconnected · No current readings".into();
        }
        match board.reading {
            Some(v) => board_diagnostics(v, board.sample_age_ms(), self.recovering()),
            None => "Waiting for sensor readings".into(),
        }
    }
    pub fn resume(&mut self) {
        self.sent = [None; 3];
        self.transition.stop();
        self.idle_delay = None;
        self.rpms.clear();
        self.samples.clear();
        self.plot.set(None);
        self.graph_options.set(None);
        if self.demo {
            return;
        }
        self.restarting = true;
        self.device = None;
        self.retry_gpu = 0.;
        board::log_event("Windows resumed. Waiting for fresh readings.");
    }
    pub fn poll(&mut self, ui: &Aspa) {
        self.poll_at(ui, Instant::now())
    }
    pub(crate) fn poll_at(&mut self, ui: &Aspa, now: Instant) {
        if let Some(obs) = &mut self.observer {
            let status = obs.poll();
            ui.set_observing(true);
            ui.set_connected(false);
            ui.set_issue(status.into());
            ui.set_failed(obs.failed);
            return;
        }
        ui.set_observing(false);
        let Some(board) = &mut self.board else { return };
        if board.failed {
            if !self.demo {
                ui.set_failed(true);
                ui.set_issue(board.issue.as_str().into());
            }
            return;
        }
        let mut target = [-1; 3];
        if self.demo {
            board.tick(target);
            return;
        }
        if !self.restarting
            && self.recovery.started.is_none()
            && let Some(v) = board.reading
        {
            for (i, f) in self.physical.iter_mut().enumerate() {
                let minimum = if i == 0 { 60 } else { v[9 + i].clamp(25, 40) };
                let t = if f.gpu && i != 0 {
                    self.device.as_ref().and_then(Gpu::temperature)
                } else {
                    Some(v[0])
                };
                target[i] = match (f.mode, t) {
                    (1, _) => f.manual.clamp(minimum, 100),
                    (-2, _) if v[7 + i] == 2 => -2,
                    (2, Some(n)) if (1..130).contains(&n) => f.at(n).clamp(minimum, 100),
                    (2, _) => {
                        let source = if f.gpu && i != 0 { "GPU" } else { "CPU" };
                        let reason = format!(
                            "{source} temperature lost. Aspa stopped the {source} curve and requested System control. Check RPM before applying again."
                        );
                        board::log_event(&reason);
                        ui.set_applied_name("".into());
                        self.idle_delay = None;
                        ui.set_delay_active(false);
                        board.issue = reason;
                        ui.set_issue(board.issue.as_str().into());
                        f.mode = 0;
                        -1
                    }
                    _ => {
                        f.mode = 0;
                        -1
                    }
                };
            }
        }
        if !self.restarting
            && let Some(index) = self.calibrating
        {
            if self
                .device
                .as_ref()
                .and_then(Gpu::temperature)
                .is_some_and(|t| (1..65).contains(&t))
            {
                target = [-1; 3];
                target[index] = -3;
            } else {
                self.calibrating = None;
                target = [-1; 3];
                ui.set_stage(-1);
                ui.set_result("The GPU is too warm or its temperature is unavailable. Check that the fan is spinning.".into());
            }
        }
        let before = board.reading.is_some();
        board.tick(target);
        if std::mem::take(&mut self.restarting) && !board.failed {
            // Discard any samples queued before sleep. Never downgrade a host fault.
            board.reading = None;
            if !board.reset {
                board.reset = true;
                board.issue = if self.physical.iter().any(can_resume) {
                    "Resuming. Checking sensors…".into()
                } else {
                    String::new()
                };
            }
            self.recovery = Default::default();
        }
        if let (Some(index), Some(v)) = (self.calibrating, board.reading) {
            ui.set_stage(v[12]);
            ui.set_trial_rpm(v[1 + index * 2]);
            ui.set_trial_duty(v[2 + index * 2]);
            if v[12] >= 6 {
                self.calibrating = None;
                let (title, text) = calibration_result(v[12], v[13], v[9 + index]);
                board::log_event(&format!(
                    "Calibration channel {}: phase {}, stable {}%, floor {}%, mode after test {}",
                    index + 1,
                    v[12],
                    v[13],
                    v[9 + index],
                    v[7 + index]
                ));
                ui.set_result_title(title.into());
                ui.set_restored_mode(
                    match v[7 + index] {
                        0 => "System control restored",
                        2 => "Previous manual setting restored",
                        _ => "Check the fan mode and RPM",
                    }
                    .into(),
                );
                ui.set_result(text.into());
            }
        }
        if board.reset || board.failed || board.reading.is_none() {
            self.sent = [None; 3];
        }
        if board.reset || board.failed {
            let preserve_rpm = self.rpm_alert.is_some()
                && board.transient
                && !board.failed
                && self.calibrating.is_none()
                && self.physical.iter().all(|f| f.mode == 0);
            if preserve_rpm {
                // A later idle timeout cannot dismiss a real RPM warning.
                board.issue = ui.get_issue().to_string();
            } else if !board.transient
                && !board.failed
                && let Some(i) = rpm_warning_index(&board.issue)
            {
                let (message, active) = rpm_warning(&board_name(ui, i), self.physical[i].mode);
                board.issue = message;
                self.rpm_alert = active.then_some(i);
            } else {
                self.rpm_alert = None;
            }
            if self.calibrating.take().is_some() {
                ui.set_stage(-1);
                ui.set_result(board.issue.as_str().into());
            }
            let delay = board.transient && !board.failed && !preserve_rpm;
            let lost = self.physical.iter().any(|f| f.mode > 0 && !can_resume(f));
            self.idle_delay = None;
            if delay && !board.issue.is_empty() {
                if !ui.get_delay_active() {
                    ui.set_delay_count(ui.get_delay_count().saturating_add(1));
                }
                if lost {
                    board.issue="Sensor delay. Some settings were stopped for safety. Check RPM and apply them again.".into();
                } else if self.physical.iter().all(|f| f.mode <= 0) {
                    self.idle_delay = Some(Default::default());
                }
            }
            ui.set_delay_active(delay && !lost && !board.issue.is_empty());
            for f in &mut self.physical {
                if !delay || !can_resume(f) {
                    f.mode = 0;
                }
            }
            if self.physical.iter().any(|f| f.mode > 0) {
                self.recovery.delay(now);
            } else {
                self.recovery = Default::default();
            }
            ui.set_pending(-1);
            ui.set_applied_name("".into());
            ui.set_comparing(false);
            ui.set_planning(false);
            ui.set_library(false);
            if matches!(
                ui.get_panel(),
                1 | 5 | 7 | 8 | 15 | 16 | 17 | 18 | 19 | 21 | 23
            ) {
                ui.set_panel(0);
            }
            ui.set_issue(board.issue.as_str().into());
        }
        // With no active targets there is no control session to resume. Only
        // dismiss a timing alert after four healthy reports. Never clear faults.
        if !board.reset
            && board.timely()
            && let Some(v) = board.reading
            && let Some(check) = &mut self.idle_delay
            && check.ready(now, v, [false; 3])
        {
            self.idle_delay = None;
            if ui.get_delay_active() {
                ui.set_delay_active(false);
                board.issue.clear();
                ui.set_issue("".into());
            }
        }
        if let Some(started) = self.recovery.started {
            let channels = std::array::from_fn(|i| self.physical[i].mode > 0);
            // Time alone neither authorizes a write nor cancels an Apply.
            // While waiting, poll sends only read (firmware control). This
            // session ends on cancellation, a hard fault or a closed pipe.
            let gpu_ok = !self.physical.iter().any(|f| f.mode == 2 && f.gpu)
                || self
                    .device
                    .as_ref()
                    .and_then(Gpu::temperature)
                    .is_some_and(|t| (1..130).contains(&t));
            if !board.reset
                && board.fresh
                && let Some(v) = board.reading
                && let Some(reason) = board::recovery_fault(v, channels)
            {
                board::log_event(reason);
                for f in &mut self.physical {
                    f.mode = 0;
                }
                self.recovery = Default::default();
                ui.set_delay_active(false);
                board.issue = reason.into();
                ui.set_issue(board.issue.as_str().into());
            } else if !gpu_ok || (board.fresh && !board.timely()) {
                self.recovery.delay(now);
            } else if board.timely()
                && let Some(v) = board.reading
                && self.recovery.ready(now, v, channels)
            {
                self.recovery = Default::default();
                board::log_event(&format!(
                    "Four fresh samples verified after {} ms. Resuming session control {:?}; RPM [{}, {}, {}]; duty [{}, {}, {}]",
                    now.saturating_duration_since(started).as_millis(),
                    channels,
                    v[1],
                    v[3],
                    v[5],
                    v[2],
                    v[4],
                    v[6]
                ));
                if ui.get_delay_active() {
                    ui.set_delay_active(false);
                    board.issue.clear();
                    ui.set_issue("".into());
                }
            }
        }
        ui.set_recovery_progress(
            self.recovery
                .started
                .map_or(-1, |_| self.recovery.progress(now) as i32),
        );
        if let Some(v) = board.reading {
            // A fresh, verified manual mode after a new Apply resolves this
            // warning. Normal System readings alone must not discard it.
            if let Some(i) = self.rpm_alert
                && board.timely()
                && self.physical[i].mode > 0
                && v[7 + i] == 1
                && v[1 + 2 * i] >= 250
                && v[12] == 0
            {
                self.rpm_alert = None;
                board.issue.clear();
                ui.set_issue("".into());
            }
            for (i, f) in self.physical.iter().enumerate() {
                if f.mode != 1 || !awaiting(self.sent[i], f.manual, v[2 + 2 * i], v[7 + i] == 1) {
                    self.sent[i] = None;
                }
            }
        }
        ui.set_connected(board.reading.is_some());
        if before != board.reading.is_some() {
            ui.set_pending(-1);
            ui.set_applied_name("".into());
            ui.set_comparing(false);
            ui.set_planning(false);
            ui.set_library(false);
            ui.set_naming(-1);
        }
        ui.set_failed(board.failed);
        if before != board.reading.is_some()
            && matches!(
                ui.get_panel(),
                1 | 5 | 7 | 8 | 15 | 16 | 17 | 18 | 19 | 21 | 23
            )
        {
            ui.set_panel(0);
        }
    }
    pub fn recovering(&self) -> bool {
        self.recovery.started.is_some()
    }
    pub fn cancel_recovery(&mut self, ui: &Aspa) {
        if !self.recovering() {
            return;
        }
        self.recovery = Default::default();
        for f in &mut self.physical {
            f.mode = 0;
        }
        self.sent = [None; 3];
        ui.set_recovery_progress(-1);
        if ui.get_delay_active() {
            ui.set_delay_active(false);
            ui.set_issue("".into());
            if let Some(b) = self.board.as_mut() {
                b.issue.clear();
            }
        }
        board::log_event("Automatic recovery cancelled by user. Last settings retained.");
    }
    pub fn simulate(t: f64) -> [i32; 2] {
        [0., 1.8].map(|k| {
            ((43. - k * 3.)
                + 3. * (t / 7. + k).sin()
                + 1.4 * (t / 1.8 + k).sin()
                + 0.7 * (t * 1.8).cos())
            .round() as i32
        })
    }
    pub fn regulate(&mut self, t: f64, p: &Profile) {
        let temps = Self::simulate(t);
        for (i, f) in p.fans.iter().enumerate() {
            let temp = self.response[i].sample(temps[usize::from(f.gpu)], p);
            self.control[i] = match f.mode {
                0 => [62, 56, 32, 45, 48][i],
                1 => f.manual,
                _ => f.at(temp),
            }
        }
    }
    pub fn sample(&mut self, t: f64) {
        self.sample_with_activity(t, true);
    }
    pub fn sample_hidden(&mut self, t: f64) {
        self.sample_with_activity(t, false);
    }
    fn sample_with_activity(&mut self, t: f64, show_activity: bool) {
        self.graph_options.set(None);
        let mut gpu_temp = self.device.as_ref().and_then(Gpu::temperature);
        if !self.demo && t >= self.retry_gpu && gpu_temp.is_none() {
            self.device = None;
            self.device = Gpu::open();
            gpu_temp = self.device.as_ref().and_then(Gpu::temperature);
            self.retry_gpu = t + 5.;
        }
        if self.samples.back().is_some_and(|(prev, _)| t - *prev > 7.) {
            self.rpms.clear();
            self.samples.clear();
            self.plot.set(None);
        }
        let values = if self.demo {
            Self::simulate(t).map(Some)
        } else {
            [self.read_board().map(|a| a[0]).filter(|n| *n > 0), gpu_temp]
        };
        if let Some(g) = self.device.as_ref().filter(|_| !self.demo) {
            let activity = show_activity.then(|| g.activity()).unwrap_or_default();
            if let Some((prev, [_, Some(old)])) = self.samples.back()
                && let Some(current) = values[1]
                && temp_jump(t - *prev, *old, current)
                && t - self.last_event >= 4.
            {
                let repeated = g.temperature();
                let activity = if show_activity {
                    activity.as_str()
                } else {
                    "hidden"
                };
                board::log_event(&format!(
                    "GPU {old} C ({}) -> {current} C ({activity}) in {:.1}s, second read {:?} C, CPU {:?} C",
                    self.activity,
                    t - *prev,
                    repeated,
                    values[0]
                ));
                self.last_event = t;
            }
            if show_activity {
                self.activity = activity;
            } else {
                self.activity.clear();
            }
        } else if !self.demo {
            self.activity.clear();
        }
        let rpm = if self.demo {
            std::array::from_fn(|i| Some(self.control[i] * [2000, 1875, 2250, 1980, 3080][i] / 100))
        } else {
            let reading = self.read_board();
            std::array::from_fn(|i| {
                reading
                    .filter(|_| i < 3)
                    .map(|v| v[1 + i * 2])
                    .filter(|n| *n >= 0)
            })
        };
        self.rpms.push_back((t, rpm));
        while self.rpms.len() > 601 || self.rpms.front().is_some_and(|v| t - v.0 > 300.) {
            self.rpms.pop_front();
        }
        self.samples.push_back((t, values));
        while self.samples.len() > 601 || self.samples.front().is_some_and(|v| t - v.0 > 300.) {
            self.samples.pop_front();
        }
    }
    fn trace(&self, i: usize, c: &Config) -> (Trace, Plot) {
        Self::series(&self.samples, i, c, false)
    }
    pub fn rpm_history(&self, ui: &Aspa, c: &Config) {
        let i = ui.get_selected() as usize;
        if i < 5 {
            ui.set_rpm_trace(Self::series(&self.rpms, i, c, true).0);
        }
    }
    fn series<const N: usize>(
        samples: &VecDeque<(f64, [Option<i32>; N])>,
        i: usize,
        c: &Config,
        rpm: bool,
    ) -> (Trace, Plot) {
        let Some(&(now, current)) = samples.back() else {
            return (
                Trace {
                    value: "—".into(),
                    degrees: -1,
                    low: "—".into(),
                    peak: "—".into(),
                    trend: "—".into(),
                    ..Default::default()
                },
                [None; STEPS + 1],
            );
        };
        let fahrenheit = c.fahrenheit;
        let format_value = move |v: Option<i32>| {
            if rpm {
                v.map_or_else(|| "—".into(), |v| slint::format!("{v}"))
            } else {
                temperature(v, fahrenheit)
            }
        };
        let span = SPAN[c.history] as f64;
        let mut visible = Vec::with_capacity(samples.len().min((span as usize + 7) * 2 + 1));
        let mut avg = None;
        let mut previous = None;
        for &(time, vals) in samples {
            let dt = time - previous.unwrap_or(time);
            previous = Some(time);
            avg = vals[i].map(|n| {
                let raw = n as f64;
                match avg {
                    Some(old) if dt > 0. && dt <= 7. && !rpm && n < 75 => {
                        raw + (old - raw) * (-dt / 4.).exp()
                    }
                    _ => raw,
                }
            });
            if now - time <= span + 7. {
                visible.push((now - time, vals[i], avg));
            }
        }
        let readings = visible
            .iter()
            .filter(|(age, _, _)| *age <= span)
            .filter_map(|(_, raw, _)| *raw);
        let low = readings.clone().min();
        let peak = readings.max();
        let mut plot = [None; STEPS + 1];
        let labels = if c.graphs {
            // The cursor reads one position at a time. Keep the raw value and
            // timestamp for each position and only format the requested label.
            let mut labels = Vec::with_capacity(STEPS * 4 + 1);
            let mut cursor = 0;
            for x in 0..=STEPS * 4 {
                let age = span * (1. - x as f64 / (STEPS * 4) as f64);
                while cursor + 1 < visible.len() && visible[cursor + 1].0 >= age {
                    cursor += 1;
                }
                let (dt, raw, left) = visible[cursor];
                let (end, right_raw, right) =
                    visible.get(cursor + 1).copied().unwrap_or(visible[cursor]);
                let v = if age > dt + 1e-6 {
                    None
                } else if (age - dt).abs() < 1e-6 {
                    left
                } else if dt - end > 7. || dt <= end {
                    None
                } else {
                    left.zip(right)
                        .map(|(a, b)| a + (b - a) * (dt - age) / (dt - end))
                };
                let (stamp, reading) = if dt - age <= age - end {
                    (dt, raw)
                } else {
                    (end, right_raw)
                };
                labels.push(v.and(reading).map(|n| (stamp, n)));
                if x % 4 == 0 {
                    plot[x / 4] = v.map(|n| n as f32);
                }
            }
            cursor_labels(labels, format_value)
        } else {
            ModelRc::default()
        };
        // Include the smoothed line and raw extremes. Use evenly spaced ticks.
        let mut bottom = low.unwrap_or(30);
        let mut top = peak.unwrap_or(50);
        for n in plot.iter().flatten() {
            bottom = bottom.min(n.floor() as i32);
            top = top.max(n.ceil() as i32);
        }
        let tick = if rpm { 50 } else { 5 };
        let base = ((bottom - 2).div_euclid(tick) * tick).max(if rpm { 0 } else { -50 });
        let step = ((top + 2 - base + 2 * tick - 1) / (2 * tick)).max(1) * tick;
        for n in plot.iter_mut().flatten() {
            *n = 90. - (*n - base as f32) * 45. / step as f32;
        }
        let mut trace = Trace {
            degrees: current[i].unwrap_or(-1),
            low: format_value(low),
            upper: format_value(Some(base + 2 * step)),
            middle: format_value(Some(base + step)),
            lower: format_value(Some(base)),
            peak: format_value(peak),
            trend: format_value(avg.map(|a| a.round() as i32)),
            value: format_value(current[i]),
            samples: labels,
            ..Default::default()
        };
        render_plot(&mut trace, &plot);
        (trace, plot)
    }
    fn graphs(&self, ui: &Aspa, c: &Config) {
        // Editing a fan or updating its acknowledgement can redraw the window
        // several times between sensor samples. Keep the current graph intact.
        let options = Some((c.history, c.fahrenheit, c.graphs));
        if self.graph_options.replace(options) == options {
            return;
        }
        let (cpu, a) = self.trace(0, c);
        let (gpu, b) = self.trace(1, c);
        let targets = [a, b];
        let old = self.plot.replace(Some(targets));
        self.transition.stop();
        let mut traces = vec![cpu, gpu];
        // Only one chart can be visible in the header. Publish the other
        // chart immediately and never animate it offscreen.
        let i = ui.get_plot() as usize;
        if let Some(old) = old
            && c.graphs
            && i < traces.len()
            && old[i] != targets[i]
            && ui
                .get_traces()
                .row_data(i)
                .is_some_and(|o| o.upper == traces[i].upper && o.lower == traces[i].lower)
            && ui.window().is_visible()
            && !ui.window().is_minimized()
            && ui.get_panel() == 0
        {
            let clock = Instant::now();
            let stop = Rc::downgrade(&self.transition);
            let weak = ui.as_weak();
            let (from, to) = (old[i], targets[i]);
            let draw = move |t: f32, trace: &mut Trace| {
                let plot = std::array::from_fn(|j| match (from[j], to[j]) {
                    (Some(start), Some(end)) => Some(start + (end - start) * t),
                    (_, end) => end,
                });
                render_plot(trace, &plot);
            };
            let target = traces[i].clone();
            draw(0., &mut traces[i]);
            let mut frame = traces[i].clone();
            self.transition
                .start(TimerMode::Repeated, Duration::from_millis(20), move || {
                    let Some(timer) = stop.upgrade() else { return };
                    let Some(u) = weak.upgrade() else {
                        timer.stop();
                        return;
                    };
                    let t = (clock.elapsed().as_secs_f32() / 0.30).min(1.);
                    let m = u.get_traces();
                    if t >= 1.
                        || u.get_plot() != i as i32
                        || !u.window().is_visible()
                        || u.window().is_minimized()
                    {
                        timer.stop();
                        m.set_row_data(i, target.clone());
                        return;
                    }
                    draw(t * t * (3. - 2. * t), &mut frame);
                    m.set_row_data(i, frame.clone());
                });
        }
        update_rows(ui.get_traces(), traces, |m| ui.set_traces(m));
    }
    pub fn draw(&self, ui: &Aspa, c: &Config, p: &Profile) {
        if ui.get_activity() != self.activity.as_str() {
            ui.set_activity(self.activity.as_str().into());
        }
        if ui.get_comparing() {
            self.rpm_history(ui, c);
        }
        self.graphs(ui, c);
        let mut rows: Vec<Row> = if self.demo {
            p.fans
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let n = self.control[i];
                    row(
                        &c.names[i],
                        Some(n * [2000, 1875, 2250, 1980, 3080][i] / 100),
                        [
                            "System",
                            "Manual",
                            if f.gpu { "GPU curve" } else { "CPU curve" },
                        ][f.mode as usize],
                        Some(n),
                    )
                })
                .collect()
        } else if let Some(g) = &self.device {
            g.fans()
                .into_iter()
                .enumerate()
                .map(|(i, (rpm, pct))| row(&format!("GPU fan {}", i + 1), rpm, "Device", pct))
                .collect()
        } else {
            vec![]
        };
        if let Some(v) = self
            .read_board()
            .or_else(|| self.recovering().then_some([-1; 14]))
        {
            let mut board_rows = Vec::with_capacity(3 + rows.len());
            for (j, name) in BOARD_FANS.into_iter().enumerate() {
                let pct = v[2 + j * 2];
                let rpm = v[1 + j * 2];
                let mode = if self.recovering() && self.physical[j].mode > 0 {
                    "Paused"
                } else if v[7 + j] < 0 {
                    "Waiting"
                } else if self.physical[j].mode > 0 && v[7 + j] == 0 {
                    "System · Pending"
                } else if v[7 + j] == 0 {
                    "System"
                } else if v[7 + j] == 1 && self.physical[j].mode == 2 {
                    if self.physical[j].gpu {
                        "GPU curve"
                    } else {
                        "CPU curve"
                    }
                } else {
                    "Manual"
                };
                let mut channel = row(
                    name,
                    (rpm >= 0).then_some(rpm),
                    mode,
                    (0..=100).contains(&pct).then_some(pct),
                );
                channel.target = if mode == "Paused" && self.physical[j].mode == 2 {
                    0
                } else {
                    self.physical[j].manual
                };
                channel.applying = self.physical[j].mode == 1
                    && awaiting(self.sent[j], channel.target, pct, v[7 + j] == 1);
                channel.floor = if j == 0 { 60 } else { v[9 + j].clamp(25, 40) };
                board_rows.push(channel);
            }
            board_rows.append(&mut rows);
            rows = board_rows;
        }
        if let Some(r) = rows.get(ui.get_selected() as usize) {
            ui.set_current(r.level.trim_end_matches('%').parse().unwrap_or(-1));
        }
        if !self.demo {
            let offset = if self.read_board().is_some() || self.recovering() {
                0
            } else {
                3
            };
            for (i, r) in rows.iter_mut().enumerate() {
                if let Some(name) = c.aliases.get(&(i + offset)) {
                    r.name = name.as_str().into();
                }
            }
        }
        if let Some(obs) = &self.observer {
            rows.extend(
                obs.fans
                    .iter()
                    .map(|(name, rpm)| row(name, Some(*rpm), "Read only", None)),
            );
        }
        update_rows(ui.get_rows(), rows, |m| ui.set_rows(m));
    }
}
#[test]
fn bounded() {
    let mut m = Monitor::new(true);
    for i in 0..1200 {
        m.sample(i as f64 / 2.)
    }
    assert_eq!(m.samples.len(), 601);
    assert_eq!(temperature(Some(40), true), "104°F");
}

#[cfg(test)]
mod plot_tests {
    use super::*;
    #[test]
    fn rpm_warnings_match_only_real_board_channels() {
        for (i, id) in [0, 2, 3].into_iter().enumerate() {
            assert_eq!(
                rpm_warning_index(&format!("No RPM on channel {id}")),
                Some(i)
            );
        }
        for issue in [
            "No RPM on channel 1",
            "No RPM on channel 30",
            "GPU 0 RPM",
            "No RPM",
            "Missing sensor",
            "Sensor queue stalled",
        ] {
            assert_eq!(rpm_warning_index(issue), None);
        }
        for mode in [1, 2] {
            let (text, active) = rpm_warning("Radiator intake", mode);
            assert!(active && text.contains("Radiator intake") && text.contains("No RPM"));
            assert!(!text.contains("stopped"));
        }
        assert!(!rpm_warning("System fan", 0).1);
        assert!(!rpm_warning("System fan", -2).1);
    }
    #[test]
    fn local_diagnostics_distinguish_zero_missing_and_external_control() {
        let v = [48, 1200, 72, -1, -1, 0, 40, 0, 2, 1, 40, 40, 0, 0];
        let text = board_diagnostics(v, 450, false);
        let lines = text.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|line| line.chars().count() <= 40));
        assert!(lines[0].contains("450 ms"));
        assert!(lines[1].contains("1200 rpm") && lines[1].contains("System"));
        assert!(
            lines[2].contains("Manual") && !lines[2].contains("rpm") && !lines[2].contains('%')
        );
        assert!(
            lines[3].contains("0 rpm") && lines[3].contains("40%") && lines[3].contains("Aspa")
        );
        assert!(board_diagnostics(v, 300, true).starts_with("Paused"));
    }
    #[test]
    fn hidden_samples_preserve_temperature_and_rpm_history() {
        let mut visible = Monitor::new(true);
        let mut hidden = Monitor::new(true);
        for t in 0..80 {
            visible.sample(5. * t as f64);
            hidden.sample_hidden(5. * t as f64);
        }
        assert_eq!(hidden.samples, visible.samples);
        assert_eq!(hidden.rpms, visible.rpms);
        assert!(!hidden.fan_alert());
        assert!(hidden.diagnostics().contains("Simulated"));
    }
    #[test]
    fn cursor_labels_format_only_the_requested_position() {
        let calls = Rc::new(std::cell::Cell::new(0));
        let count = calls.clone();
        let labels = cursor_labels(vec![Some((2., 40)); STEPS * 4 + 1], move |v| {
            count.set(count.get() + 1);
            temperature(v, true)
        });
        assert_eq!(labels.row_count(), 241);
        assert_eq!(calls.get(), 0);
        assert_eq!(labels.row_data(45).unwrap(), "104°F · -2s");
        assert_eq!(calls.get(), 1);
        assert!(labels.row_data(241).is_none());
        assert_eq!(calls.get(), 1);
    }
    #[test]
    fn cursor_labels_preserve_raw_readings_and_gaps() {
        let mut m = Monitor::new(true);
        let mut c = Config {
            history: 0,
            ..Default::default()
        };
        m.samples.extend([
            (0., [Some(40), None]),
            (2., [Some(52), None]),
            (30., [Some(60), None]),
        ]);
        let tr = m.trace(0, &c).0;
        assert_eq!(tr.samples.row_data(0).unwrap(), "40°C · -30s");
        assert_eq!(tr.samples.row_data(16).unwrap(), "52°C · -28s");
        assert_eq!(tr.samples.row_data(120).unwrap(), "—");
        assert_eq!(tr.samples.row_data(240).unwrap(), "60°C · -0s");
        c.graphs = false;
        let disabled = m.trace(0, &c).0;
        assert_eq!(disabled.samples.row_count(), 0);
        assert_eq!(disabled.value, tr.value);
    }
    #[test]
    fn unchanged_rows_do_not_notify_slint() {
        struct Changes(std::cell::Cell<usize>);
        impl Model for Changes {
            type Data = i32;
            fn row_count(&self) -> usize {
                3
            }
            fn row_data(&self, i: usize) -> Option<i32> {
                Some(i as i32)
            }
            fn set_row_data(&self, _: usize, _: i32) {
                self.0.set(self.0.get() + 1)
            }
            fn model_tracker(&self) -> &dyn slint::ModelTracker {
                &()
            }
        }
        let data = Rc::new(Changes(std::cell::Cell::new(0)));
        update_rows(data.clone().into(), vec![0, 1, 2], |_| panic!());
        assert_eq!(data.0.get(), 0);
        update_rows(data.clone().into(), vec![0, 4, 2], |_| panic!());
        assert_eq!(data.0.get(), 1);
    }
    #[test]
    fn calibration_distinguishes_usable_limits_from_failure() {
        let (title, body) = calibration_result(7, 30, 35);
        assert_eq!(title, "Minimum found · 35%");
        assert!(body.contains("30%") && body.contains("25%") && body.contains("5 points"));
        assert!(
            calibration_result(6, 20, 25)
                .1
                .contains("five steps passed")
        );
        assert!(!calibration_result(7, 40, 40).1.contains("5 points"));
        let (title, body) = calibration_result(7, 0, 40);
        assert!(!title.contains("complete"));
        assert!(body.contains("40%"));
    }
    #[test]
    fn tray_samples_form_a_continuous_trend_with_raw_labels() {
        let mut m = Monitor::new(true);
        let c = Config::default();
        for t in (0..=60).step_by(5) {
            m.samples.push_back((t as f64, [Some(42); 2]));
        }
        m.samples.push_back((61., [Some(62); 2]));
        let (tr, plot) = m.trace(0, &c);
        assert_eq!(tr.line.matches('M').count(), 1);
        assert!(plot.iter().all(Option::is_some));
        assert_eq!(tr.value, "62°C");
        assert_eq!(tr.trend, "46°C");
        m.samples.push_back((62., [Some(80); 2]));
        assert_eq!(m.trace(0, &c).0.trend, "80°C");
        m.resume();
        assert!(m.samples.is_empty());
    }
    #[test]
    fn peak_uses_direct_samples_in_selected_window() {
        let mut m = Monitor::new(true);
        m.samples.extend([
            (0., [Some(90), None]),
            (1., [Some(63), None]),
            (31., [Some(40), None]),
        ]);
        let c = Config {
            history: 0,
            fahrenheit: true,
            ..Default::default()
        };
        assert_eq!(m.trace(0, &c).0.peak, "145°F");
        assert_eq!(m.trace(1, &c).0.peak, "—");
        assert_eq!(m.trace(0, &c).0.low, "104°F");
        assert_eq!(m.trace(0, &c).0.degrees, 40);
    }
    #[test]
    fn requested_duty_waits_only_for_confirmation() {
        let sent = Some(Instant::now());
        assert!(awaiting(sent, 65, 40, true));
        assert!(awaiting(sent, 65, 65, false));
        assert!(!awaiting(sent, 65, 65, true));
        assert!(!awaiting(None, 65, 40, false));
        assert!(!awaiting(
            Some(Instant::now() - Duration::from_secs(4)),
            65,
            40,
            true
        ));
    }
    #[test]
    fn rpm_history_uses_rpm_even_in_fahrenheit() {
        let mut m = Monitor::new(true);
        m.control[0] = 50;
        m.sample(0.);
        m.control[0] = 60;
        m.sample(1.);
        let c = Config {
            fahrenheit: true,
            ..Default::default()
        };
        let tr = Monitor::series(&m.rpms, 0, &c, true).0;
        assert_eq!(tr.low, "1000");
        assert_eq!(tr.value, "1200");
        assert_eq!(tr.samples.row_data(240).unwrap(), "1200 · -0s");
        m.resume();
        assert!(m.rpms.is_empty());
    }
    #[test]
    fn same_size_updates_existing_model() {
        let data = model(vec![1, 2, 3]);
        update_rows(data.clone(), vec![1, 4, 3], |_| {
            panic!("unexpected replacement")
        });
        assert_eq!(data.row_data(1), Some(4));
    }
    #[test]
    fn display_does_not_bridge_sensor_gaps() {
        let mut p = [Some(10.); STEPS + 1];
        p[23] = None;
        p[STEPS] = Some(25.);
        let mut trace = Trace::default();
        render_plot(&mut trace, &p);
        assert_eq!(trace.line.matches('M').count(), 2);
        assert_eq!(trace.end, 25.);
    }
}

#[test]
fn detects_only_abrupt_gpu_changes() {
    assert!(temp_jump(1., 60, 50));
    assert!(temp_jump(6., 40, 48));
    assert!(!temp_jump(7., 40, 60));
    assert!(!temp_jump(0., 40, 60));
    assert!(!temp_jump(1., 40, 41));
}
