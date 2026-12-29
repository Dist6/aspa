//! Only the small, separately launched sensor host uses administrator privileges.
use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows_sys::{
    Win32::{
        Foundation::CloseHandle,
        System::{Pipes::GetNamedPipeServerProcessId, Threading::GetProcessId},
        UI::Shell::*,
    },
    core::w,
};
pub type Reading = [i32; 14];
type Command = (Instant, [i32; 3]);
// A slow sensor read must not keep the oldest duty or replay a backlog.
// An expired request is never renewed without another UI poll.
fn latest(first: Command, pending: &Receiver<Command>) -> Command {
    pending.try_iter().last().unwrap_or(first)
}
enum Event {
    Startup(&'static str),
    Sample(Reading, Instant),
    Delay(String),
    Paused(String),
    Closed(String),
}
fn valid_sample(v: &Reading) -> bool {
    (v[0] == -1 || (1..130).contains(&v[0]))
        && (0..3).all(|i| {
            (-1..=100_000).contains(&v[1 + i * 2])
                && (-1..=100).contains(&v[2 + i * 2])
                && (0..=2).contains(&v[7 + i])
        })
        && [v[10], v[11]]
            .iter()
            .all(|n| (25..=40).contains(n) && n % 5 == 0)
        && (0..=7).contains(&v[12])
        && (v[13] == 0 || ((20..=40).contains(&v[13]) && v[13] % 5 == 0))
}
fn decode(line: &str) -> Event {
    let raw = line.trim();
    if let Some(s) = raw.strip_prefix("WARN ") {
        if let Some(times) = s.strip_prefix("Control paused after timeout | ") {
            if !times.is_empty()
                && times.split(',').count() == 4
                && times.split(',').all(|part| part.parse::<u64>().is_ok())
            {
                log_event(&format!(
                    "Timeout timing ms (chip,cpu,checks,total): {times}"
                ));
                return Event::Delay("Control paused after timeout".into());
            }
        }
        return if s == "Control paused after timeout" {
            Event::Delay(s.into())
        } else {
            Event::Paused(s.into())
        };
    }
    if let Some(s) = raw.strip_prefix("ERROR ") {
        return Event::Closed(s.into());
    }
    match raw
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()
        .and_then(|v| v.try_into().ok())
    {
        Some(v) if valid_sample(&v) => Event::Sample(v, Instant::now()),
        _ => Event::Closed("Unexpected sensor reply".into()),
    }
}
pub(crate) fn log_event(reason: &str) {
    if cfg!(test) || (cfg!(feature = "preview") && std::env::args().any(|v| v == "--preview")) {
        return;
    }
    // File I/O must never hold up the UI heartbeat or the pipe reader.
    static LOG: std::sync::OnceLock<Option<SyncSender<(u64, String)>>> = std::sync::OnceLock::new();
    let tx = LOG.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<(u64, String)>(32);
        thread::Builder::new()
            .name("aspa-events".into())
            .spawn(move || {
                for (stamp, reason) in rx {
                    write_event(stamp, &reason);
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = tx {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = tx.try_send((stamp, reason.chars().take(320).collect()));
    }
}
fn write_event(stamp: u64, reason: &str) {
    let path = crate::model::Config::path().with_file_name("sensors.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if path.metadata().is_ok_and(|m| m.len() > 262144) {
        let _ = std::fs::rename(&path, path.with_extension("previous.log"));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{stamp} {reason}");
    }
}

fn describe(v: Reading) -> String {
    format!(
        "CPU {} C; RPM {:?}; duty {:?}; modes {:?} (CPU/rear/front)",
        v[0],
        [v[1], v[3], v[5]],
        [v[2], v[4], v[6]],
        &v[7..10]
    )
}
fn rpm_jump(a: Reading, b: Reading, i: usize) -> bool {
    let previous = a[1 + 2 * i];
    let current = b[1 + 2 * i];
    previous > 0
        && current > 0
        && previous.abs_diff(current) >= 250
        && u64::from(previous.abs_diff(current)) * 5 >= previous as u64
}
// Only transport interruptions are eligible for recovery. Host safety
// warnings and a closed pipe always require a new explicit Apply.
pub(crate) fn recovery_fault(v: Reading, channels: [bool; 3]) -> Option<&'static str> {
    if !(1..75).contains(&v[0]) {
        Some("Recovery stopped. Check CPU temperature before applying again.")
    } else if (0..3).any(|i| v[1 + 2 * i] < 250 || !(1..=100).contains(&v[2 + 2 * i])) {
        Some("Recovery stopped. Check fan RPM and speed readings before applying again.")
    } else if (0..3).any(|i| channels[i] && v[7 + i] == 2) {
        Some(
            "Another manual setting was detected. Check for other controllers before applying again.",
        )
    } else {
        None
    }
}
#[derive(Default)]
pub(crate) struct Recovery {
    pub started: Option<Instant>,
    good: u8,
    previous: Option<Instant>,
}
impl Recovery {
    pub fn progress(&self, now: Instant) -> u8 {
        if self
            .previous
            .is_some_and(|p| now.saturating_duration_since(p) <= Duration::from_millis(1200))
        {
            self.good
        } else {
            0
        }
    }
    pub fn delay(&mut self, now: Instant) {
        self.started.get_or_insert(now);
        self.good = 0;
        self.previous = None;
    }
    pub fn ready(&mut self, now: Instant, v: Reading, channels: [bool; 3]) -> bool {
        self.good = self.progress(now);
        self.previous = Some(now);
        let valid = (1..70).contains(&v[0])
            && v[12] == 0
            && (0..3).all(|i| {
                v[1 + i * 2] >= 250
                    && (1..=100).contains(&v[2 + i * 2])
                    && (!channels[i] || v[7 + i] == 0)
            });
        self.good = if valid { (self.good + 1).min(4) } else { 0 };
        self.good >= 4
    }
}
pub struct Board {
    requests: SyncSender<Command>,
    data: Receiver<Event>,
    pub issue: String,
    pub reset: bool,
    pub reading: Option<Reading>,
    pub failed: bool,
    last: Instant,
    last_jump: [Option<Instant>; 3],
    pub fresh: bool,
    pub transient: bool,
    awaiting_first: bool,
    pub startup: &'static str,
}
impl Board {
    pub fn sample_age_ms(&self) -> u128 {
        self.last.elapsed().as_millis()
    }
    pub fn timely(&self) -> bool {
        self.fresh && !self.reset && self.last.elapsed() < Duration::from_millis(1500)
    }
    pub fn ready_for_plan(&self) -> bool {
        !self.failed
            && !self.reset
            && self.reading.is_some()
            && self.last.elapsed() < Duration::from_secs(2)
    }
    pub fn connect() -> Self {
        // Eight 500 ms polls cover the entire 3.5 s host watchdog window.
        let (tx, rx) = mpsc::sync_channel(8);
        let (out, data) = mpsc::channel();
        thread::spawn(move || {
            if let Err(e) = run(rx, &out) {
                let _ = out.send(Event::Closed(e));
            }
        });
        Self {
            requests: tx,
            issue: String::new(),
            reset: false,
            data,
            reading: None,
            failed: false,
            last: Instant::now(),
            last_jump: [None; 3],
            fresh: false,
            transient: false,
            awaiting_first: true,
            startup: "Starting sensor helper…",
        }
    }
    pub fn tick(&mut self, targets: [i32; 3]) {
        self.reset = false;
        self.fresh = false;
        self.transient = true;
        loop {
            match self.data.try_recv() {
                Ok(Event::Startup(label)) => self.startup = label,
                Ok(Event::Sample(v, received)) => {
                    self.awaiting_first = false;
                    if let Some(old) = self.reading {
                        // Targets were computed before draining the response queue.
                        // Don't take over a new external setting seen in this reply.
                        if (0..3).any(|i| targets[i] > 0 && old[7 + i] != 2 && v[7 + i] == 2) {
                            self.transient = false;
                            self.warn("Another manual setting was detected. Check for other controllers before applying again.".into());
                        }
                        let dt = received.saturating_duration_since(self.last);
                        for (i, channel) in [0, 2, 3].into_iter().enumerate() {
                            if dt <= Duration::from_secs(3)
                                && rpm_jump(old, v, i)
                                && self.last_jump[i].is_none_or(|last| {
                                    received.saturating_duration_since(last)
                                        >= Duration::from_secs(10)
                                })
                            {
                                log_event(&format!(
                                    "RPM jump channel {channel}: {} -> {} in {}ms; target {:?}; {}",
                                    old[1 + 2 * i],
                                    v[1 + 2 * i],
                                    dt.as_millis(),
                                    targets,
                                    describe(v)
                                ));
                                self.last_jump[i] = Some(received);
                            }
                        }
                    } else if !self.issue.is_empty() {
                        log_event(&format!("Sensor stream back: {}", describe(v)));
                    }
                    self.fresh = true;
                    self.reading = Some(v);
                    self.last = received;
                }
                Ok(Event::Delay(reason)) => {
                    self.awaiting_first = false;
                    self.warn(reason);
                    self.reading = None;
                }
                Ok(Event::Paused(reason)) => {
                    self.awaiting_first = false;
                    self.transient = false;
                    self.warn(reason);
                    self.reading = None;
                }
                Ok(Event::Closed(reason)) => {
                    self.warn(reason);
                    self.reading = None;
                    self.failed = true;
                    return;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.warn("Sensor host exited".into());
                    self.failed = true;
                    self.reading = None;
                    return;
                }
            }
        }
        if self.reading.is_some() && self.last.elapsed() > Duration::from_secs(3) {
            self.warn(format!(
                "Sensor sample timed out ({} ms)",
                self.last.elapsed().as_millis()
            ));
            self.fresh = false;
            self.reading = None;
        }
        // Serve sends the initial report before reading requests. UAC and pc.Open
        // can take seconds, during which no poll can be consumed.
        if self.awaiting_first {
            return;
        }
        let safe = if self.reset || self.reading.is_none() {
            [-1, -1, -1]
        } else {
            targets
        };
        if let Err(e) = self.requests.try_send((Instant::now(), safe)) {
            self.reading = None;
            self.fresh = false;
            match e {
                mpsc::TrySendError::Full(_) => {
                    self.warn("Sensor queue stalled. Waiting for fresh readings.".into())
                }
                mpsc::TrySendError::Disconnected(_) => {
                    self.transient = false;
                    self.failed = true;
                    self.warn("Sensor host disconnected".into());
                }
            }
        }
    }
    fn warn(&mut self, reason: String) {
        if !self.reset && self.issue != reason {
            if let Some(v) = self.reading {
                log_event(&format!("{reason}; last {}", describe(v)));
            } else {
                log_event(&reason);
            }
        }
        self.issue = reason;
        self.reset = true;
    }
}
fn run(requests: Receiver<Command>, out: &mpsc::Sender<Event>) -> Result<(), String> {
    let name = format!(
        "Aspa{}",
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    );
    let dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Missing app directory")?
        .to_owned();
    let helper = dir.join("Aspa.Sensors.exe");
    if !helper.is_file() {
        return Err("Aspa.Sensors.exe is missing. Keep it in the same folder as Aspa.exe.".into());
    }
    use std::os::windows::process::CommandExt;
    let _ = out.send(Event::Startup("Checking hardware and other controllers…"));
    let check = std::process::Command::new(&helper)
        .arg("--preflight")
        .creation_flags(0x08000000)
        .output()
        .map_err(|_| "Could not start Aspa.Sensors.exe. Check the app folder.")?;
    if !check.status.success() {
        let message = String::from_utf8_lossy(&check.stdout);
        if check.status.code() == Some(10)
            && let Some(name) = message.trim().strip_prefix("Another controller is open: ")
        {
            return Err(format!(
                "{name} is running. To use Aspa for fan control, close {name} and select Reconnect."
            ));
        }
        return Err("Hardware check failed. Keep Aspa.Sensors.exe and the matching hardware folder beside Aspa.exe.".into());
    }
    let _ = out.send(Event::Startup("Waiting for Windows permission…"));
    let path: Vec<_> = helper.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<_> = format!("{} {name}", std::process::id())
        .encode_utf16()
        .chain([0])
        .collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as _,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: path.as_ptr(),
        lpParameters: args.as_ptr(),
        lpVerb: w!("runas"),
        nShow: 0,
        ..Default::default()
    };
    // The UI stays unprivileged. Verify the peer before accepting readings.
    let pid = unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            let e = std::io::Error::last_os_error();
            return Err(if e.raw_os_error() == Some(1223) {
                "Permission declined. Click Reconnect to allow motherboard access.".into()
            } else {
                format!("Sensor launch: {e}")
            });
        }
        let id = GetProcessId(info.hProcess);
        CloseHandle(info.hProcess);
        id
    };
    let _ = out.send(Event::Startup("Connecting to sensors…"));
    let started = Instant::now();
    let file = loop {
        if let Ok(f) = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(0)
            .open(format!(r"\\.\pipe\{name}"))
        {
            break f;
        }
        if started.elapsed() > Duration::from_secs(8) {
            return Err("Sensor startup timed out".into());
        }
        thread::sleep(Duration::from_millis(75));
    };
    let mut peer = 0;
    if unsafe { GetNamedPipeServerProcessId(file.as_raw_handle(), &mut peer) } == 0
        || peer != pid
        || pid == 0
    {
        return Err("Sensor process validation failed".into());
    }
    let _ = out.send(Event::Startup("Reading fan speeds…"));
    exchange(BufReader::new(file), requests, out)
}
fn exchange<T: std::io::Read + Write>(
    mut pipe: BufReader<T>,
    requests: Receiver<Command>,
    out: &mpsc::Sender<Event>,
) -> Result<(), String> {
    let mut paused = false;
    let mut controlling = false;
    let mut request_time: Option<Instant> = None;
    let mut last_slow: Option<Instant> = None;
    loop {
        let mut line = String::new();
        if pipe.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("Sensor host closed the pipe".into());
        }
        let mut event = decode(&line);
        // A reply received just now may have spent seconds in a sensor call.
        // Bound its age by the start of the request, including time queued in the UI.
        if let (Some(sent), Event::Sample(_, stamp)) = (request_time, &mut event) {
            *stamp = sent;
        }
        if let Some(sent) = request_time
            && sent.elapsed() >= Duration::from_millis(750)
            && last_slow.is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            log_event(&format!(
                "Slow sensor reply: {} ms, control active={controlling}",
                sent.elapsed().as_millis()
            ));
            last_slow = Some(Instant::now());
        }
        let mut require_read = false;
        match event {
            Event::Closed(reason) => return Err(reason),
            Event::Paused(_) | Event::Delay(_) => {
                require_read = true;
                paused = true;
                controlling = false;
            }
            _ => {}
        }
        if out.send(event).is_err() {
            return Ok(());
        }
        let (sent, targets) = match requests.recv_timeout(Duration::from_millis(2400)) {
            Ok(v) => latest(v, &requests),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                if controlling {
                    paused = true;
                    controlling = false;
                    let _ = out.send(Event::Delay(
                        "UI heartbeat missed; system control requested".into(),
                    ));
                }
                request_time = Some(Instant::now());
                writeln!(pipe.get_mut(), "read").map_err(|e| e.to_string())?;
                continue;
            }
        };
        let stale = sent.elapsed() > Duration::from_millis(1500);
        if stale && controlling {
            paused = true;
            let _ = out.send(Event::Delay(format!(
                "Manual control released. Last command was {} ms old. Check sensor response.",
                sent.elapsed().as_millis()
            )));
        }
        if !stale && targets == [-1, -1, -1] {
            paused = false;
        }
        request_time = Some(Instant::now());
        if stale || require_read || paused || targets == [-1, -1, -1] {
            writeln!(pipe.get_mut(), "read").map_err(|e| e.to_string())?;
            controlling = false;
        } else {
            writeln!(
                pipe.get_mut(),
                "set {} {} {}",
                targets[0],
                targets[1],
                targets[2]
            )
            .map_err(|e| e.to_string())?;
            controlling = true;
        }
    }
}
#[cfg(feature = "preview")]
pub fn check_session(ui: &crate::Aspa) {
    let (tx, rx) = mpsc::sync_channel(8);
    let (out, data) = mpsc::channel();
    let mut monitor = crate::monitor::Monitor::new(false);
    let good = [41, 1200, 60, 800, 40, 700, 40, 0, 0, 0, 40, 40, 0, 0];
    monitor.board = Some(Board {
        requests: tx,
        data,
        issue: String::new(),
        reset: false,
        reading: Some(good),
        failed: false,
        last: Instant::now(),
        last_jump: [None; 3],
        fresh: false,
        transient: false,
        awaiting_first: false,
        startup: "Starting sensor helper…",
    });
    // Exercise real editor paths against this in-process channel only.
    {
        use slint::Model;
        let mut app = crate::App::new(crate::Config::default(), false, true, false, true);
        app.monitor = monitor;
        app.sync(ui);

        ui.set_connected(true);
        ui.set_issue("".into());
        ui.set_failed(false);
        ui.set_panel(0);
        crate::preview::snapshot(ui, "connected");
        out.send(Event::Delay(
            "Sensor queue stalled. Waiting for fresh readings.".into(),
        ))
        .unwrap();
        app.monitor.poll(ui);
        assert_eq!(rx.try_recv().unwrap().1, [-1; 3]);
        for n in 1..=4 {
            out.send(Event::Sample(good, Instant::now())).unwrap();
            app.monitor.poll(ui);
            assert_eq!(rx.try_recv().unwrap().1, [-1; 3]);
            assert_eq!(ui.get_delay_active(), n < 4);
            if n == 2 {
                crate::preview::snapshot(ui, "delay-main");
                ui.set_panel(3);
                crate::preview::snapshot(ui, "delay-settings");
                ui.set_panel(22);
                crate::preview::snapshot(ui, "delay-details");
                ui.set_panel(0);
            }
        }
        assert_eq!(ui.get_issue(), "");
        assert!(app.monitor.physical.iter().all(|f| f.mode == 0));
        let original = app.monitor.physical.clone();
        // Reproduce an applied front intake at 40%, firmware at 60%, with
        // repeated slow replies spanning both former expiry windows.
        let mut firmware = good;
        firmware[5] = 1832;
        firmware[6] = 60;
        let start = Instant::now();
        let step = |app: &mut crate::App, ms, event, expected| {
            out.send(event).unwrap();
            app.monitor.poll_at(ui, start + Duration::from_millis(ms));
            assert_eq!(
                rx.try_recv().unwrap().1,
                expected,
                "unexpected command at {ms} ms"
            );
        };
        let fresh = || Event::Sample(firmware, Instant::now());
        let delay = || Event::Delay("Control paused after timeout".into());
        let read = [-1; 3];
        let target = [-1, -1, 40];
        app.edit(ui, 2);
        ui.set_mode(1);
        ui.set_speed(40);
        app.apply(ui);
        let remembered = app.c.last_ms7c56.clone();
        step(&mut app, 0, fresh(), target);
        step(&mut app, 500, delay(), read);
        app.sync(ui);
        assert_eq!(ui.get_rows().row_data(2).unwrap().level, "—");
        for n in 1..=70 {
            step(&mut app, n * 2000, fresh(), read);
            assert_eq!(ui.get_recovery_progress(), 1);
            assert_eq!(app.monitor.physical[2].mode, 1);
            if n % 5 == 0 {
                step(&mut app, n * 2000 + 500, delay(), read);
            }
        }
        for n in 1..=3 {
            step(&mut app, 141000 + n * 500, fresh(), read);
        }
        step(
            &mut app,
            143000,
            Event::Sample(firmware, Instant::now() - Duration::from_millis(1595)),
            read,
        );
        assert_eq!(ui.get_recovery_progress(), 0);
        for n in 1..=4 {
            step(&mut app, 143000 + n * 500, fresh(), read);
            if n == 2 {
                app.sync(ui);
                let front = ui.get_rows().row_data(2).unwrap();
                assert_eq!(front.mode, "Paused");
                assert_eq!((front.target, front.pct), (40, 60));
                crate::preview::snapshot(ui, "paused-target");
                app.edit(ui, 2);
                assert_eq!(ui.get_panel(), 22);
                crate::preview::snapshot(ui, "paused-details");
                ui.set_panel(0);
            }
        }
        step(&mut app, 145500, fresh(), target);
        assert_eq!(app.c.last_ms7c56, remembered);
        assert!(!app.monitor.recovering());
        step(&mut app, 146000, delay(), read);
        ui.set_panel(22);
        app.action(ui, 34, "");
        for n in 1..=8 {
            step(&mut app, 146000 + n * 500, fresh(), read);
        }
        assert_eq!(app.c.last_ms7c56, remembered);
        assert!(!app.monitor.recovering());
        // Ownership can change between the fourth report and the next poll.
        app.monitor.physical = remembered.clone().unwrap();
        step(&mut app, 151000, delay(), read);
        for n in 1..=4 {
            step(&mut app, 151000 + n * 500, fresh(), read);
        }
        let mut taken = firmware;
        taken[9] = 2;
        step(&mut app, 153500, Event::Sample(taken, Instant::now()), read);
        for n in 1..=5 {
            step(&mut app, 153500 + n * 500, fresh(), read);
        }
        assert!(ui.get_issue().contains("Another manual"));
        assert_eq!(app.c.last_ms7c56, remembered);
        ui.set_issue("".into());
        app.monitor.physical = original.clone();
        app.monitor.board.as_mut().unwrap().reading = Some(good);
        app.sync(ui);
        let mut saved = original.clone();
        saved[0].mode = 2;
        saved[2].mode = 1;
        saved[2].manual = 40;
        app.c.last_ms7c56 = Some(saved.clone());
        app.show_restore(ui);
        assert_eq!(ui.get_panel(), 23);
        crate::preview::snapshot(ui, "restore");
        ui.set_panel(0);
        app.plan(ui, 10, 0);
        assert_eq!(app.monitor.physical, original);
        app.plan(ui, 0, 0);
        app.plan(ui, 9, 0);
        assert_eq!(ui.get_panel(), 23);
        let board = app.monitor.board.as_mut().unwrap();
        board.last = Instant::now();
        board.reading.as_mut().unwrap()[5] = 0;
        app.plan(ui, 10, 0);
        assert_eq!(app.monitor.physical, original);
        assert!(rx.try_recv().is_err());
        ui.set_tip("".into());
        app.monitor.board.as_mut().unwrap().reading = Some(good);
        app.plan(ui, 10, 0);
        assert_eq!(app.monitor.physical, saved);
        app.monitor.physical = original;
        app.monitor.sent = [None; 3];
        app.c.last_ms7c56 = None;
        app.sync(ui);
        app.plan(ui, 0, 0);
        crate::preview::snapshot(ui, "profile-fans");
        ui.set_panel(0);
        app.monitor.board.as_mut().unwrap().last = Instant::now();
        app.tray_profile(ui, 3);
        assert_eq!(ui.get_panel(), 16);
        assert_eq!(ui.get_plan_title(), "Gaming");
        assert!(ui.get_plan_needs_gpu());
        assert!(app.monitor.physical.iter().all(|f| f.mode == 0));
        assert!(rx.try_recv().is_err());
        crate::preview::snapshot(ui, "gaming-no-gpu");
        // Losing or recovering the GPU reading while the review stays open
        // must change availability, never issue a command.
        let previous_traces = ui.get_traces();
        ui.set_traces(crate::model(vec![
            crate::Trace {
                degrees: 48,
                value: "48°C".into(),
                ..Default::default()
            },
            crate::Trace {
                degrees: 43,
                value: "43°C".into(),
                ..Default::default()
            },
        ]));
        assert!(!ui.get_plan_needs_gpu());
        crate::preview::snapshot(ui, "gaming");
        ui.set_traces(previous_traces);
        assert!(ui.get_plan_needs_gpu());
        assert!(rx.try_recv().is_err());
        app.plan(ui, 6, 0);
        assert!(app.monitor.physical.iter().all(|f| f.mode == 0));
        assert!(rx.try_recv().is_err());
        ui.set_tip("".into());
        app.plan(ui, 0, 0);
        app.plan(ui, 1, 1);
        crate::preview::snapshot(ui, "profile-review");
        app.plan(ui, 2, 1);
        assert!(ui.get_planning());
        assert!(ui.get_curved());
        ui.set_mode(1);
        ui.set_speed(57);
        app.plan(ui, 3, 0);
        assert!(ui.get_plan_dirty());
        ui.set_panel(17);
        ui.set_plan_name("Evening".into());
        app.plan(ui, 5, 0);
        assert!(!ui.get_plan_dirty());
        assert_eq!(app.c.banks[0].len(), 5);
        assert!(app.monitor.physical.iter().all(|f| f.mode == 0));
        app.monitor.board.as_mut().unwrap().last = Instant::now();
        app.plan(ui, 6, 0);
        assert_eq!(app.monitor.physical[1].manual, 57);
        assert_eq!(app.monitor.physical[0].mode, 2);
        assert_eq!(app.monitor.physical[2].mode, 2);
        assert!(rx.try_recv().is_err());
        // Saving a named copy of the active setup must not issue commands.
        let active = app.monitor.physical.clone();
        app.plan(ui, 0, 0);
        app.monitor.board.as_mut().unwrap().last = Instant::now();
        app.plan(ui, 11, 0);
        assert_eq!(ui.get_panel(), 17);
        ui.set_plan_name("Quiet".into());
        app.plan(ui, 5, 0);
        assert!(!ui.get_tip().is_empty());
        assert_eq!(app.c.banks[0].len(), 5);
        ui.set_tip("".into());
        ui.set_plan_name("Streaming".into());
        app.plan(ui, 5, 0);
        assert_eq!(app.c.banks[0][5].fans, active);
        assert_eq!(ui.get_applied_name(), "Streaming");
        assert_eq!(app.monitor.physical, active);
        assert!(rx.try_recv().is_err());
        app.plan(ui, 0, 0);
        crate::preview::snapshot(ui, "custom-profiles");
        ui.set_panel(0);
        app.action(ui, 29, "");
        assert_ne!(ui.get_panel(), 6);
        ui.set_panel(8);
        app.action(ui, 32, "");
        ui.set_panel(3);
        ui.set_page(2);
        crate::preview::snapshot(ui, "hardware-ready");
        ui.set_panel(24);
        ui.set_diagnostics(app.monitor.diagnostics().into());
        crate::preview::snapshot(ui, "diagnostics");
        ui.set_page(0);
        ui.set_panel(20);
        crate::preview::snapshot(ui, "updates");
        app.edit(ui, 1);
        ui.set_mode(1);
        ui.set_speed(53);
        app.saved_action(ui, 0, 0);
        ui.set_profile_name("Desk".into());
        app.saved_action(ui, 1, 0);
        assert_eq!(
            ui.get_saved_details().row_data(0).unwrap(),
            "Manual  ·  53%"
        );
        app.preview = false;
        ui.set_profile_name("Cannot save".into());
        app.saved_action(ui, 1, 0);
        app.saved_action(ui, 3, 0);
        assert_eq!(app.c.saved.len(), 1);
        assert_eq!(app.c.saved[0].0, "Desk");
        app.preview = true;
        ui.set_speed(76);
        app.saved_action(ui, 2, 0);
        assert_eq!(ui.get_speed(), 53);
        assert_eq!(app.monitor.physical[1].mode, 0);
        app.apply(ui);
        assert_eq!(app.c.last_ms7c56.as_ref().unwrap()[1].manual, 53);
        for _ in 0..3 {
            app.sync(ui);
            let row = ui.get_rows().row_data(1).unwrap();
            assert!(row.applying);
            assert_eq!((row.target, row.pct), (53, 40));
        }
        crate::preview::snapshot(ui, "applying");
        let mut confirmed = good;
        confirmed[4] = 53;
        confirmed[8] = 1;
        app.monitor.board.as_mut().unwrap().reading = Some(confirmed);
        app.sync(ui);
        let row = ui.get_rows().row_data(1).unwrap();
        assert!(!row.applying);
        assert_eq!(row.pct, 53);
        app.monitor.board.as_mut().unwrap().reading = Some(good);
        app.monitor.sent[1] = None;
        app.monitor.physical[1].mode = 0;
        app.edit(ui, 0);
        app.saved_action(ui, 0, 0);
        assert_eq!(ui.get_saved_names().row_count(), 0);
        ui.set_library(false);
        app.edit(ui, 2);
        app.monitor.physical[1].mode = 1;
        app.action(ui, 29, "");
        assert!(ui.get_blocked().contains("Rear exhaust"));
        app.action(ui, 30, "");
        assert!(app.monitor.calibrating.is_none());
        assert!(rx.try_recv().is_err());
        app.action(ui, 33, "");
        assert_eq!(ui.get_selected(), 1);
        assert_eq!(ui.get_panel(), 1);
        assert_eq!(ui.get_mode(), 0);
        assert_eq!(app.monitor.physical[1].mode, 1);
        assert!(rx.try_recv().is_err());
        app.monitor.physical[1].mode = 0;
        assert!(!app.check_calibration(ui));
        assert!(ui.get_blocked().contains("GPU temperature"));
        app.monitor.board.as_mut().unwrap().reading = None;
        assert!(!app.check_calibration(ui));
        app.monitor.board.as_mut().unwrap().reading = Some(good);
        app.action(ui, 31, "");
        app.monitor.physical[2].gpu = true;
        app.monitor.physical[2].mode = 2;
        app.monitor.poll(ui);
        assert_eq!(rx.try_recv().unwrap().1, [-1; 3]);
        assert_eq!(app.monitor.physical[2].mode, 0);
        assert!(ui.get_issue().contains("GPU temperature lost"));
        app.monitor.physical[2].gpu = false;
        crate::preview::snapshot(ui, "curve-interrupted");
        ui.set_issue("".into());
        monitor = app.monitor;
    }
    monitor.physical[1].mode = 1;
    monitor.physical[1].manual = 40;
    monitor.physical[2].mode = 2;
    let duty = monitor.physical[2].at(41);
    monitor.resume();
    out.send(Event::Sample(good, Instant::now())).unwrap();
    monitor.poll(ui);
    assert!(monitor.read_board().is_none());
    assert_eq!(rx.try_recv().unwrap().1, [-1; 3]);
    let mut poll = |event, expected| {
        out.send(event).unwrap();
        monitor.poll(ui);
        assert_eq!(rx.try_recv().unwrap().1, expected);
    };
    for _ in 0..4 {
        poll(Event::Sample(good, Instant::now()), [-1; 3]);
    }
    for _ in 0..345_600 {
        poll(Event::Sample(good, Instant::now()), [-1, 40, duty]);
    }
    poll(Event::Delay("Late sample".into()), [-1; 3]);
    for _ in 0..4 {
        poll(Event::Sample(good, Instant::now()), [-1; 3]);
    }
    poll(Event::Sample(good, Instant::now()), [-1, 40, duty]);
    assert!(!ui.get_delay_active());
    poll(Event::Paused("No RPM on channel 2".into()), [-1; 3]);
    for _ in 0..8 {
        poll(Event::Sample(good, Instant::now()), [-1; 3]);
    }
    assert!(ui.get_issue().contains("No RPM"));
    ui.set_fan_alert(monitor.fan_alert());
    assert!(ui.get_fan_alert());
    ui.set_panel(22);
    crate::preview::snapshot(ui, "fan-alert");
    ui.set_panel(0);
    ui.set_fan_alert(false);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_board_keeps_fresh_manual_then_honors_release() {
        let (tx, rx) = mpsc::sync_channel(8);
        let old = Instant::now() - Duration::from_secs(2);
        for n in 0..7200 {
            tx.send((old, [-1, 60, 60])).unwrap();
            tx.send((Instant::now(), [-1, 40, 40])).unwrap();
            let (time, duty) = latest(rx.recv().unwrap(), &rx);
            assert_eq!(duty, [-1, 40, 40]);
            assert!(time > old);
            assert!(rx.try_recv().is_err(), "backlog at poll {n}");
        }
        tx.send((Instant::now(), [-1, 40, 40])).unwrap();
        tx.send((Instant::now(), [-1; 3])).unwrap();
        assert_eq!(latest(rx.recv().unwrap(), &rx).1, [-1; 3]);
    }
    #[test]
    fn expired_control_requires_fresh_release_before_rearming() {
        struct Host {
            commands: Vec<String>,
            tx: SyncSender<Command>,
        }
        impl std::io::Read for Host {
            fn read(&mut self, mut buf: &mut [u8]) -> std::io::Result<usize> {
                let now = Instant::now();
                let manual = [-1, 40, 40];
                let cmd = match self.commands.len() {
                    0 | 2 | 4 => (now, manual),
                    1 => (now - Duration::from_secs(2), manual),
                    3 => (now, [-1; 3]),
                    _ => return Ok(0),
                };
                self.tx.send(cmd).unwrap();
                buf.write(b"41 1200 60 800 40 700 40 0 1 1 40 40 0 0\n")
            }
        }
        impl Write for Host {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                for &byte in b {
                    if self.commands.last().is_none_or(|s| s.ends_with('\n')) {
                        self.commands.push(String::new());
                    }
                    self.commands.last_mut().unwrap().push(byte as char);
                }
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (tx, rx) = mpsc::sync_channel(8);
        let (out, events) = mpsc::channel();
        let mut host = Host {
            commands: vec![],
            tx,
        };
        assert_eq!(
            exchange(BufReader::new(&mut host), rx, &out).unwrap_err(),
            "Sensor host closed the pipe"
        );
        assert_eq!(
            host.commands,
            [
                "set -1 40 40\n",
                "read\n",
                "read\n",
                "read\n",
                "set -1 40 40\n"
            ]
        );
        assert_eq!(
            events
                .try_iter()
                .filter(|e| matches!(e, Event::Delay(_)))
                .count(),
            1
        );
    }
    #[test]

    fn only_timing_faults_can_resume() {
        assert!(matches!(
            decode("WARN Control paused after timeout"),
            Event::Delay(_)
        ));
        for reason in [
            "No RPM on channel 2",
            "CPU thermal guard",
            "Another controller is open",
            "PWM mismatch",
        ] {
            assert!(matches!(
                decode(&format!("WARN {reason}")),
                Event::Paused(_)
            ));
        }
    }
    #[test]
    fn recovery_rejects_unsafe_signals_and_external_control() {
        let base = [57, 1156, 64, 941, 60, 1832, 60, 0, 0, 0, 40, 40, 0, 0];
        assert!(recovery_fault(base, [false, false, true]).is_none());
        for (idx, value) in [(0, 75), (0, -1), (5, 0), (3, 200), (6, 0), (9, 2)] {
            let mut v = base;
            v[idx] = value;
            assert!(recovery_fault(v, [false, false, true]).is_some());
        }
    }
    #[test]
    fn recovery_needs_consecutive_fresh_healthy_readings() {
        let mut r = Recovery::default();
        let start = Instant::now();
        let good = [41, 1200, 60, 800, 40, 700, 40, 0, 0, 0, 40, 40, 0, 0];
        let mut now = start;
        r.delay(now);
        for (index, bad) in [(0, 80), (3, 0), (8, 2), (12, 1), (5, -1)] {
            let mut sample = good;
            sample[index] = bad;
            for v in [good, good, good, sample] {
                now += Duration::from_millis(500);
                assert!(!r.ready(now, v, [false, true, true]));
            }
        }
        for ms in [500, 500, 500, 3000, 500, 500] {
            now += Duration::from_millis(ms);
            assert!(!r.ready(now, good, [false, true, true]));
        }
        assert!(r.ready(now + Duration::from_millis(500), good, [false, true, true]));
    }
    #[test]
    fn calibration_protocol() {
        let Event::Sample(v, _) = decode("41 1200 60 800 40 700 40 0 2 2 25 40 6 20") else {
            panic!()
        };
        assert_eq!(&v[10..], &[25, 40, 6, 20]);
        assert!(matches!(
            decode("41 1200 60 800 40 700 40 0 2 2"),
            Event::Closed(_)
        ));
    }
    #[test]
    fn malformed_readings_never_enable_control() {
        let good = [41, 1200, 60, 800, 40, 700, 40, 0, 0, 0, 40, 40, 0, 0];
        for (i, n) in [
            (0, 130),
            (1, -2),
            (2, 200),
            (4, 101),
            (7, 3),
            (8, -1),
            (10, 20),
            (11, 26),
            (12, 8),
            (13, 100),
        ] {
            let mut v = good;
            v[i] = n;
            let text = v.map(|n| n.to_string()).join(" ");
            assert!(matches!(decode(&text), Event::Closed(_)));
        }
    }
    #[test]
    fn diagnostic_thresholds() {
        let mut a = [0; 14];
        a[3] = 950;
        let mut b = a;
        b[3] = 1250;
        assert!(rpm_jump(a, b, 1));
        assert!(!rpm_jump(a, b, 0));
        b[3] = 1000;
        assert!(!rpm_jump(a, b, 1));
        b[3] = -1;
        assert!(!rpm_jump(a, b, 1));
    }
    #[test]
    fn errors_are_distinct() {
        assert!(matches!(decode("WARN Sensor busy"), Event::Paused(_)));
        assert!(matches!(
            decode("ERROR Unsupported board"),
            Event::Closed(_)
        ));
        assert!(matches!(decode("1 2 3"), Event::Closed(_)));
    }
    #[test]
    fn stalled_queue_cannot_confirm_a_manual_command() {
        let (tx, _rx) = mpsc::sync_channel(1);
        tx.send((Instant::now(), [-1; 3])).unwrap();
        let (_out, data) = mpsc::channel();
        let mut b = Board {
            requests: tx,
            data,
            issue: String::new(),
            reset: false,
            reading: Some([1; 14]),
            failed: false,
            last: Instant::now(),
            last_jump: [None; 3],
            fresh: false,
            transient: true,
            awaiting_first: false,
            startup: "",
        };
        b.tick([80, 80, 80]);
        assert!(b.reset && b.reading.is_none() && !b.fresh);
    }
    #[test]
    fn timing_details_never_reclassify_a_safety_failure() {
        assert!(matches!(
            decode("WARN Control paused after timeout | 220,1400,1,1621"),
            Event::Delay(_)
        ));
        assert!(matches!(
            decode("WARN Control paused after timeout | Invalid RPM"),
            Event::Paused(_)
        ));
    }
    #[test]
    fn startup_waits_for_first_report_without_filling_the_queue() {
        let (tx, rx) = mpsc::sync_channel(1);
        let (out, data) = mpsc::channel();
        let mut b = Board {
            requests: tx,
            data,
            issue: String::new(),
            reset: false,
            reading: None,
            failed: false,
            last: Instant::now(),
            last_jump: [None; 3],
            fresh: false,
            transient: false,
            awaiting_first: true,
            startup: "",
        };
        for _ in 0..60 {
            b.tick([-1; 3]);
            assert!(!b.reset);
        }
        assert!(rx.try_recv().is_err());
        out.send(Event::Sample([1; 14], Instant::now())).unwrap();
        b.tick([-1; 3]);
        assert!(b.fresh && !b.reset);
        assert_eq!(rx.try_recv().unwrap().1, [-1; 3]);
    }
    #[test]
    fn warning_suppresses_queued_control() {
        let (tx, rx) = mpsc::sync_channel(8);
        let (out, data) = mpsc::channel();
        let mut b = Board {
            requests: tx,
            data,
            issue: "Mismatch".into(),
            reset: false,
            reading: Some([0; 14]),
            failed: false,
            last: Instant::now(),
            last_jump: [None; 3],
            fresh: false,
            transient: false,
            awaiting_first: false,
            startup: "Starting sensor helper…",
        };
        out.send(Event::Paused("Mismatch".into())).unwrap();
        b.tick([60, 70, 80]);
        assert!(b.reset && !b.failed);
        assert_eq!(rx.recv().unwrap().1, [-1, -1, -1]);
        out.send(Event::Sample([1; 14], Instant::now())).unwrap();
        b.tick([-1, -1, -1]);
        assert!(b.reading.is_some() && !b.failed);
        assert_eq!(rx.recv().unwrap().1, [-1; 3]);
        out.send(Event::Sample(
            [1; 14],
            Instant::now() - Duration::from_secs(4),
        ))
        .unwrap();
        b.tick([60, 40, 40]);
        assert!(b.reset && !b.fresh && b.reading.is_none());
        assert_eq!(rx.recv().unwrap().1, [-1; 3]);
    }
}
