#![windows_subsystem = "windows"]
mod board;
mod controller;
mod gpu;
mod library;
mod model;
mod monitor;
mod observer;
mod plans;
mod updates;
mod windows;
use controller::App;
use model::Config;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
include!("../ui/window.rs");
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(v)).into()
}
fn notice(ui: &Aspa, s: &str) {
    if ui.get_panel() != 2 {
        ui.set_tip(s.into());
        return;
    }
    ui.set_message(s.into());
    let w = ui.as_weak();
    let text = ui.get_message();
    Timer::single_shot(Duration::from_secs(4), move || {
        if let Some(u) = w.upgrade()
            && u.get_message() == text
        {
            u.set_message("".into())
        }
    });
}
fn main() -> Result<(), slint::PlatformError> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--gpu-power-reader")) {
        gpu::serve();
        return Ok(());
    }
    // A preview command sent to the distribution build must never start a board session.
    if !cfg!(feature = "preview")
        && std::env::args_os().any(|s| s == "--preview" || s == "--gpu-check")
    {
        return Ok(());
    }
    #[cfg(feature = "preview")]
    if std::env::args_os().any(|s| s == "--gpu-check") {
        return preview::gpu_check();
    }
    let preview = cfg!(feature = "preview") && std::env::args().any(|s| s == "--preview");
    let demo = std::env::args().any(|s| s == "--demo");
    let instance = if preview {
        None
    } else {
        match windows::Instance::acquire(demo) {
            Ok(Some(owner)) => Some(owner),
            Ok(None) => return Ok(()),
            Err(e) => return Err(slint::PlatformError::Other(e.to_string())),
        }
    };
    // A second launch only signals the current instance. Avoid constructing
    // a second window or initializing the renderer for that path.
    let ui = Aspa::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_build_id(option_env!("ASPA_BUILD_ID").unwrap_or("").into());
    let tray = if preview {
        None
    } else {
        windows::Tray::new(ui.get_mark())
    };
    let loaded = if preview {
        Ok(Config::default())
    } else {
        Config::load(&Config::path())
    };
    let valid = loaded.is_ok();
    let mut app = App::new(
        loaded.unwrap_or_default(),
        valid,
        preview,
        tray.is_some(),
        demo,
    );

    if preview || demo {
        app.monitor.regulate(app.elapsed, &app.profile);
        app.monitor.sample(app.elapsed);
    } else {
        // First LIVE sample runs from the clock after show(). Let the
        // window paint before probing GPU libraries on the UI thread.
        ui.set_loading("Starting sensor helper…".into());
    }
    app.sync(&ui);
    if !valid {
        notice(&ui, "Unreadable settings preserved. Session only.")
    }
    let minimized = app.c.minimized;
    let state = Rc::new(RefCell::new(app));
    macro_rules! bind{($hook:ident,|$a:ident,$u:ident $(,$x:ident)*|$body:block)=>{{
 let state=state.clone();let weak=ui.as_weak();
 ui.$hook(move|$($x),*|{let handle=weak.unwrap();let $u=&handle;let Ok(mut guard)=state.try_borrow_mut()else{return};let $a=&mut *guard;$body});
 }}}
    ui.on_curve_path(|a, b, c, d, curved, floor| {
        model::Fan {
            points: [a, b, c, d],
            curved,
            manual: 0,
            mode: 2,
            gpu: false,
        }
        .path(floor)
        .into()
    });
    ui.on_curve_speed(|a, b, c, d, curved, t| {
        model::Fan {
            points: [a, b, c, d],
            curved,
            manual: 0,
            mode: 2,
            gpu: false,
        }
        .at(t)
    });
    bind!(on_plan, |a, u, op, i| { a.plan(u, op, i) });
    bind!(on_inspect_sensors, |a, u| {
        if u.get_panel() == 24 {
            u.set_diagnostics(a.monitor.diagnostics().into());
        }
    });
    bind!(on_compare, |a, u| {
        if u.get_panel() == 1 && u.get_mode() == 2 && a.c.graphs {
            a.monitor.rpm_history(u, &a.c);
            u.set_comparing(true);
        }
    });
    let _updates = updates::bind(
        &ui,
        tray.as_ref().map(windows::Tray::hwnd),
        !preview && !demo && valid && !std::env::args().any(|s| s == "--measure"),
    );
    bind!(on_edit, |a, u, i| { a.edit(u, i) });
    bind!(on_adjust, |a, u, i, v| {
        let mut f = a.profile.fans[u.get_selected() as usize].clone();
        f.points = std::array::from_fn(|n| u.get_points().row_data(n).unwrap());
        f.adjust(
            i as usize,
            if a.monitor.demo {
                v
            } else if u.get_selected() == 0 {
                v.max(60)
            } else {
                v.max(u.get_minimum())
            },
        );
        u.get_points()
            .set_row_data(i as usize, f.points[i as usize]);
    });
    bind!(on_apply, |a, u| { a.apply(u) });
    bind!(on_rename, |a, u, i, name| {
        if model::valid_name(name.trim()) {
            if a.monitor.demo {
                a.c.names[i as usize] = name.trim().into();
            } else {
                let id = i as usize
                    + if a.monitor.read_board().is_some() || a.monitor.recovering() {
                        0
                    } else {
                        3
                    };
                a.c.aliases.insert(id, name.trim().into());
            }
            a.persist(u);
            a.sync(u)
        } else {
            notice(
                u,
                "Use 1–24 characters for the fan name. Your previous name is unchanged.",
            )
        }
    });
    bind!(on_saved_action, |a, u, op, index| {
        a.saved_action(u, op, index)
    });
    bind!(on_action, |a, u, i, name| { a.action(u, i, &name) });
    bind!(on_option, |a, u, i, v| { a.option(u, i, v) });
    bind!(on_choose, |a, u, i| { a.choose(u, i as usize) });
    let s = state.clone();
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        let Ok(a) = s.try_borrow() else {
            return slint::CloseRequestResponse::KeepWindowShown;
        };
        if a.tray && a.c.close_tray {
            return slint::CloseRequestResponse::HideWindow;
        }
        if a.dirty() {
            let u = weak.unwrap();
            u.set_panel(2);
            notice(&u, "Save or discard edits before quitting.");
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });
    let clock = Timer::default();
    let tray_hwnd = tray.as_ref().map(windows::Tray::hwnd);
    let weak = ui.as_weak();
    let start = Instant::now();
    let mut clipped_size = None;
    let mut next = 0.;
    let mut control = 0.;
    #[cfg(feature = "preview")]
    let inspection = state.clone();
    if !preview {
        clock.start(TimerMode::Repeated, Duration::from_millis(100), move || {
            let Some(u) = weak.upgrade() else { return };
            let Ok(mut a) = state.try_borrow_mut() else {
                return;
            };
            let a = &mut *a;
            if instance.as_ref().is_some_and(windows::Instance::requested) {
                let _ = u.show();
                u.window().set_minimized(false);
                u.window().request_redraw();
                next = 0.;
            }
            for id in windows::events() {
                if id == 2 && !a.dirty() {
                    let _ = slint::quit_event_loop();
                    return;
                }
                let _ = u.show();
                u.window().set_minimized(false);
                next = 0.;
                if id == 2 {
                    u.set_panel(2);
                    notice(&u, "Save or discard edits before quitting.")
                }
                if id == usize::MAX {
                    if matches!(u.get_panel(), 0 | 3 | 9 | 20)
                        && u.get_pending() < 0
                        && u.get_naming() < 0
                        && u.get_tip().is_empty()
                    {
                        u.set_panel(20);
                        u.set_page(0);
                    }
                    continue;
                }
                if id >= 3 {
                    a.tray_profile(&u, id - 3)
                }
            }
            if u.window().is_minimized() && a.tray && a.c.minimize_tray && u.window().is_visible() {
                let _ = u.hide();
            }
            let hidden = !u.window().is_visible() || u.window().is_minimized();
            if hidden {
                clipped_size = None;
            }
            if !hidden && clipped_size != Some(u.window().size()) {
                windows::round_corners(u.window());
                clipped_size = Some(u.window().size());
                u.window().request_redraw();
                next = 0.;
            }
            if hidden && a.monitor.calibrating.take().is_some() {
                u.set_panel(0);
                control = 0.;
            }
            let now = start.elapsed().as_secs_f64();
            a.elapsed = now + 60.;
            if windows::resumed() {
                a.monitor.resume();
                next = 0.;
                control = 0.;
            }
            let poll_due = now >= control;
            if poll_due && !a.monitor.demo {
                let was_connected = u.get_connected();
                let was_failed = u.get_failed();
                let was_recovering = a.monitor.recovering();
                let waiting = a.monitor.sent.iter().any(Option::is_some);
                a.monitor.poll(&u);
                let alert = a.monitor.fan_alert();
                if u.get_fan_alert() != alert {
                    u.set_fan_alert(alert);
                    if let Some(hwnd) = tray_hwnd {
                        windows::fan_status(hwnd, alert);
                    }
                }
                if !hidden && u.get_panel() == 24 {
                    u.set_diagnostics(a.monitor.diagnostics().into());
                }
                if waiting && !hidden && now < next {
                    a.monitor.draw(&u, &a.c, &a.profile);
                }
                if u.get_panel() == 6 && u.get_stage() == -2 {
                    a.check_calibration(&u);
                }
                if !u.get_loading().is_empty() {
                    if u.get_connected() || u.get_failed() || !u.get_issue().is_empty() {
                        next = 0.;
                    } else if let Some(board) = &a.monitor.board {
                        u.set_loading(board.startup.into());
                    }
                }
                if was_connected != u.get_connected()
                    || was_failed != u.get_failed()
                    || was_recovering != a.monitor.recovering()
                {
                    next = 0.;
                    u.set_naming(-1);
                }

                control = now + 0.5;
            }
            if now >= control && a.monitor.demo {
                a.monitor.poll(&u);
                a.monitor.regulate(a.elapsed, &a.profile);
                control = now + 1.;
            }
            if let Some(gpu) = a.monitor.device.as_mut() {
                let details = !hidden && u.get_panel() == 5;
                gpu.details(details);
                if details && poll_due && now < next {
                    u.set_activity(gpu.activity().into());
                }
            }
            let period = if hidden && a.c.reduce {
                5.
            } else {
                monitor::PERIOD[a.c.interval] as f64 / 1000.
            };
            if now >= next || next > now + period {
                if hidden && a.c.reduce {
                    a.monitor.sample_hidden(a.elapsed);
                } else {
                    a.monitor.sample(a.elapsed);
                }
                if !u.get_loading().is_empty()
                    && (a.monitor.demo
                        || u.get_connected()
                        || u.get_failed()
                        || !u.get_issue().is_empty())
                {
                    u.set_loading("".into());
                }
                next = now + period;
                if !hidden {
                    a.monitor.draw(&u, &a.c, &a.profile)
                }
            }
            if !hidden
                && a.offer_restore
                && u.get_panel() == 0
                && u.get_pending() < 0
                && u.get_naming() < 0
                && u.get_loading().is_empty()
                && u.get_tip().is_empty()
                && u.get_issue().is_empty()
                && u.get_connected()
                && a.monitor.can_apply_plan()
            {
                a.show_restore(&u);
            }
        });
    }
    let window = ui.as_weak();
    ui.on_frame_action(move |close| {
        let u = window.unwrap();
        if close {
            u.window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        } else {
            u.window().set_minimized(true);
        }
    });
    // Move without entering the blocking Windows move loop. The sensor timer must keep ticking.
    let window = ui.as_weak();
    ui.on_drag_by(move |dx, dy| {
        let u = window.unwrap();
        let win = u.window();
        let pos = win.position();
        let scale = win.scale_factor();
        win.set_position(slint::PhysicalPosition::new(
            pos.x + (dx * scale).round() as i32,
            pos.y + (dy * scale).round() as i32,
        ));
    });
    ui.show()?;
    windows::round_corners(ui.window());
    if std::env::args().any(|s| s == "--measure") {
        Timer::single_shot(Duration::from_secs(10), || {
            let _ = slint::quit_event_loop();
        });
    }
    if minimized {
        ui.window().set_minimized(true)
    }
    #[cfg(feature = "preview")]
    if preview {
        preview::start(&ui, inspection)
    } else if std::env::args().any(|s| s == "--inspect") {
        preview::hardware(&ui)
    }
    slint::run_event_loop_until_quit()
}
#[cfg(feature = "preview")]
mod preview;
