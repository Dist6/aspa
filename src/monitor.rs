use crate::{gpu::Gpu, model::*, *};
use std::{collections::VecDeque, fmt::Write};
pub const PERIOD: [u64; 4] = [500, 1000, 2000, 5000];
pub const SPAN: [u64; 4] = [30, 60, 120, 300];
// Preserve delegate identity during polling so Slint keeps pointer capture and focus.
fn update_rows<T: Clone + 'static>(old: ModelRc<T>, next: Vec<T>, set: impl FnOnce(ModelRc<T>)) {
    if old.row_count() != next.len() {
        set(model(next));
        return;
    }
    for (i, row) in next.into_iter().enumerate() {
        old.set_row_data(i, row);
    }
}
const STEPS: usize = 60;
type Plot = [Option<f32>; STEPS + 1];
// Keep the last requested duty separate from the measured duty while the bridge responds.
fn awaiting(sent: Option<Instant>, requested: i32, actual: i32, manual: bool) -> bool {
    sent.is_some_and(|at| at.elapsed() < Duration::from_secs(3))
        && !(manual && (requested - actual).abs() <= 1 && actual >= 0)
}
fn render_plot(trace: &mut Trace, plot: &Plot) {
    let mut line = String::new();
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
    transition: Rc<Timer>,
    pub observer: Option<observer::Observer>,
    pub board: Option<board::Board>,
    wake: Option<Instant>,
    restarting: bool,
    retry_gpu: f64,
    recovery: board::Recovery,
    idle_delay: Option<board::Recovery>,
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
        rpm: rpm.map_or("— rpm".into(), |v| {
            if v >= 1000 {
                format!("{},{:03} rpm", v / 1000, v % 1000).into()
            } else {
                format!("{v} rpm").into()
            }
        }),
        applying: false,
        target: 0,
        floor: 0,
        pct: pct.unwrap_or(0),
        mode: mode.into(),
        level: pct.map_or("—".into(), |v| format!("{v}%").into()),
    }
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
fn temperature(v: Option<i32>, f: bool) -> String {
    match v {
        None => "—".into(),
        Some(t) if f => format!("{}°F", (t * 9 + 2) / 5 + 32),
        Some(t) => format!("{t}°C"),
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
            transition: Rc::new(Timer::default()),
            board: None,
            observer: None,
            wake: None,
            restarting: false,
            retry_gpu: 0.,
            recovery: Default::default(),
            idle_delay: None,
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
            self.device = Gpu::open();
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
    pub fn resume(&mut self) {
        self.sent = [None; 3];
        self.transition.stop();
        self.idle_delay = None;
        self.rpms.clear();
        self.samples.clear();
        self.plot.set(None);
        if self.demo {
            return;
        }
        self.wake = Some(Instant::now());
        self.restarting = true;
        self.device = None;
        self.retry_gpu = 0.;
        board::log_event("Windows resumed. Waiting for fresh readings.");
    }
    pub fn poll(&mut self, ui: &Aspa) {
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
                let text = if v[13] > 0 {
                    format!(
                        "The fan ran steadily at {}%. Aspa will use {}% as the minimum for this session.",
                        v[13],
                        v[9 + index]
                    )
                } else {
                    "No lower speed confirmed. Limit stays at 40%.".into()
                };
                ui.set_result(text.into());
            }
        }
        if board.reset || board.failed || board.reading.is_none() {
            self.sent = [None; 3];
        }
        if board.reset || board.failed {
            if self.calibrating.take().is_some() {
                ui.set_stage(-1);
                ui.set_result(board.issue.as_str().into());
            }
            let delay = board.transient && !board.failed;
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
                self.recovery.delay(Instant::now());
            } else {
                self.recovery = Default::default();
            }
            ui.set_pending(-1);
            ui.set_applied_name("".into());
            ui.set_comparing(false);
            ui.set_planning(false);
            ui.set_library(false);
            if matches!(ui.get_panel(), 1 | 5 | 7 | 8 | 15 | 16 | 17 | 18 | 19 | 21) {
                ui.set_panel(0);
            }
            ui.set_issue(board.issue.as_str().into());
        }
        // With no active targets there is no control session to resume. Only
        // dismiss a timing alert after four healthy reports. Never clear faults.
        if !board.reset
            && board.fresh
            && let Some(v) = board.reading
            && let Some(check) = &mut self.idle_delay
            && check.ready(Instant::now(), v, [false; 3])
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
            let expired = match self.wake {
                Some(wake) => wake.elapsed() > Duration::from_secs(120),
                None => started.elapsed() > Duration::from_secs(30),
            };
            if expired {
                for f in &mut self.physical {
                    f.mode = 0;
                }
                self.recovery = Default::default();
                ui.set_delay_active(false);
                board.issue = "Recovery expired. Check RPM and apply again.".into();
                board::log_event(&board.issue);
                ui.set_issue(board.issue.as_str().into());
            } else if !board.reset
                && board.fresh
                && let Some(v) = board.reading
                && (!self.physical.iter().any(|f| f.mode == 2 && f.gpu)
                    || self.device.as_ref().and_then(Gpu::temperature).is_some())
                && self.recovery.ready(Instant::now(), v, channels)
            {
                self.recovery = Default::default();
                board::log_event(&format!(
                    "Four fresh samples verified. Resuming session control {:?}; RPM [{}, {}, {}]; duty [{}, {}, {}]",
                    channels, v[1], v[3], v[5], v[2], v[4], v[6]
                ));
                if ui.get_delay_active() {
                    ui.set_delay_active(false);
                    board.issue.clear();
                    ui.set_issue("".into());
                }
            }
        }
        if self.recovery.started.is_none() {
            self.wake = None;
        }
        if let Some(v) = board.reading {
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
            && matches!(ui.get_panel(), 1 | 5 | 7 | 8 | 15 | 16 | 17 | 18 | 19 | 21)
        {
            ui.set_panel(0);
        }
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
            let activity = g.activity();
            if let Some((prev, [_, Some(old)])) = self.samples.back()
                && let Some(current) = values[1]
                && temp_jump(t - *prev, *old, current)
                && t - self.last_event >= 4.
            {
                let repeated = g.temperature();
                board::log_event(&format!(
                    "GPU {old} C ({}) -> {current} C ({activity}) in {:.1}s, second read {:?} C, CPU {:?} C",
                    self.activity,
                    t - *prev,
                    repeated,
                    values[0]
                ));
                self.last_event = t;
            }
            self.activity = activity;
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
        let format_value = |v: Option<i32>| {
            if rpm {
                v.map_or_else(|| "—".to_owned(), |v| v.to_string())
            } else {
                temperature(v, c.fahrenheit)
            }
        };
        let span = SPAN[c.history] as f64;
        let mut visible = Vec::new();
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
        let mut labels = Vec::new();
        if c.graphs {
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
                labels.push(SharedString::from(if v.is_some() {
                    format!("{} · -{stamp:.0}s", format_value(reading))
                } else {
                    "—".into()
                }));
                if x % 4 == 0 {
                    plot[x / 4] = v.map(|n| n as f32);
                }
            }
        }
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
            low: format_value(low).into(),
            upper: format_value(Some(base + 2 * step)).into(),
            middle: format_value(Some(base + step)).into(),
            lower: format_value(Some(base)).into(),
            peak: format_value(peak).into(),
            trend: format_value(avg.map(|a| a.round() as i32)).into(),
            value: format_value(current[i]).into(),
            samples: model(labels),
            ..Default::default()
        };
        render_plot(&mut trace, &plot);
        (trace, plot)
    }
    fn graphs(&self, ui: &Aspa, c: &Config) {
        let (cpu, a) = self.trace(0, c);
        let (gpu, b) = self.trace(1, c);
        let targets = [a, b];
        let old = self.plot.replace(Some(targets));
        self.transition.stop();
        let mut traces = vec![cpu, gpu];
        if let Some(from) = old.filter(|prev| {
            c.graphs
                && ui.get_plot() >= 0
                && traces.iter().enumerate().all(|(i, t)| {
                    ui.get_traces()
                        .row_data(i)
                        .is_some_and(|o| o.upper == t.upper && o.lower == t.lower)
                })
                && *prev != targets
                && ui.window().is_visible()
                && !ui.window().is_minimized()
                && ui.get_panel() == 0
        }) {
            let clock = Instant::now();
            let stop = Rc::downgrade(&self.transition);
            let weak = ui.as_weak();
            let draw = move |t: f32, traces: &mut [Trace]| {
                for i in 0..2 {
                    let plot = std::array::from_fn(|j| match (from[i][j], targets[i][j]) {
                        (Some(start), Some(end)) => Some(start + (end - start) * t),
                        (_, end) => end,
                    });
                    render_plot(&mut traces[i], &plot);
                }
            };
            draw(0., &mut traces);
            let mut frames = traces.clone();
            self.transition
                .start(TimerMode::Repeated, Duration::from_millis(20), move || {
                    let Some(timer) = stop.upgrade() else { return };
                    let Some(u) = weak.upgrade() else {
                        timer.stop();
                        return;
                    };
                    let t = (clock.elapsed().as_secs_f32() / 0.30).min(1.);
                    if t >= 1. {
                        timer.stop();
                    }
                    if !u.window().is_visible() || u.window().is_minimized() {
                        timer.stop();
                        return;
                    }
                    draw(t * t * (3. - 2. * t), &mut frames);
                    let m = u.get_traces();
                    for (i, frame) in frames.iter().enumerate() {
                        m.set_row_data(i, frame.clone());
                    }
                });
        }
        update_rows(ui.get_traces(), traces, |m| ui.set_traces(m));
    }
    pub fn draw(&self, ui: &Aspa, c: &Config, p: &Profile) {
        ui.set_activity(self.activity.as_str().into());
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
        if let Some(v) = self.read_board() {
            let mut board_rows = Vec::new();
            for (j, name) in ["CPU fan", "Rear exhaust", "Front intake"]
                .into_iter()
                .enumerate()
            {
                let pct = v[2 + j * 2];
                let rpm = v[1 + j * 2];
                let mode = if self.recovery.started.is_some()
                    && self.physical[j].mode > 0
                    && v[7 + j] == 0
                {
                    "Paused"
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
                channel.target = self.physical[j].manual;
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
            let offset = if self.read_board().is_some() { 0 } else { 3 };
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
