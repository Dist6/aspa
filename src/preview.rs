use super::*;
pub fn hardware(ui: &Aspa) {
    let w = ui.as_weak();
    Timer::single_shot(Duration::from_secs(16), move || {
        let u = w.unwrap();
        snapshot(&u, "hardware");
        if u.get_connected() {
            u.set_anchor(162.);
            u.invoke_edit(0);
            u.set_mode(1);
            snapshot(&u, "cpu-manual");
            u.set_anchor(231.);
            u.invoke_edit(1);
            u.set_mode(2);
            snapshot(&u, "hardware-curve");
            u.set_mode(1);
            snapshot(&u, "hardware-manual");
            u.set_panel(3);
            snapshot(&u, "hardware-settings");
        }
        let _ = slint::quit_event_loop();
    });
}
pub(crate) fn snapshot(u: &Aspa, name: &str) {
    let frame = u.window().take_snapshot().unwrap();
    let folder = if frame.width() > 500 {
        "previews/0.4.2/gaming/150"
    } else {
        "previews/0.4.2/gaming"
    };
    std::fs::create_dir_all(folder).unwrap();
    let file = std::fs::File::create(format!("{folder}/aspa-{name}.png")).unwrap();
    let mut e = png::Encoder::new(file, frame.width(), frame.height());
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(frame.as_bytes())
        .unwrap();
}
fn pointer(u: &Aspa, x: f32, y: f32, click: bool) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    u.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    if click {
        u.window()
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        u.window()
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }
}
pub fn start(ui: &Aspa, inspection: Rc<RefCell<App>>) {
    let w = ui.as_weak();
    let mut step = 0;

    let timer = Rc::new(Timer::default());
    let keep = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(340), move || {
        let u = w.unwrap();
        // Perform native window checks after snapshots so focus changes cannot affect them.
        if step == 29 {
            windows::round_corners(u.window());
            windows::check_frame(u.window());
            let original = u.window().position();
            u.invoke_drag_by(10., 6.);
            assert_ne!(u.window().position(), original);
            u.window().set_position(original);
            pointer(&u, 348., 27., true);
            step += 1;
            return;
        }
        if step == 30 {
            assert!(u.window().is_minimized());
            u.window().set_minimized(false);
            step += 1;
            return;
        }
        if (31..=35).contains(&step){
            if step%2==1{
                windows::check_frame(u.window());
                if step<35 {
                    pointer(&u,348.,27.,true);
                    step+=1;
                    return;
                }
                snapshot(&u,"after-restore");
            } else {
                assert!(u.window().is_minimized());
                u.window().set_minimized(false);
                step+=1;
                return;
            }
        }
        if step == 35 {
            keep.stop();
            pointer(&u, 380., 27., true);
            Timer::single_shot(Duration::from_secs(1), || {
                panic!("Close button did not quit")
            });
            return;
        }
        let names = [
            "overview",
            "manual",
            "curve",
            "profiles",
            "settings",
            "hover",
            "hover-updated",
            "gpu",
            "case",
            "calibration",
            "progress",
            "warning",
            "case-curve",
            "gpu-linear", "iris-curve", "", "",
            "iris",
            "monitoring",
            "hardware-demo",
            "about",
            "history",
            "startup",
            "iris-fans",
            "",
            "cpu-hover",
            "graph-hover",
            "gpu-hover",
            "graph-closed",
        ];
        if step == 5 {
            let mut a = inspection.borrow_mut();
            let a = &mut *a;
            for n in 0..5 {
                a.monitor.sample(61. + n as f64);
                a.monitor.regulate(61. + n as f64, &a.profile);
                a.monitor.draw(&u, &a.c, &a.profile);
            }
        }
        if !names[step].is_empty(){snapshot(&u, names[step]);}
        step += 1;
        match step {
            1 => {
                let original = u.get_rows();
                let mut rows: Vec<Row> = original.iter().take(3).collect();
                for channel in 1..=2 {
                    rows.push(Row {
                        name: format!("GPU fan {channel}").into(),
                        mode: "Device".into(),
                        level: "0%".into(),
                        rpm: "0 rpm".into(),
                        ..Default::default()
                    });
                }
                u.set_rows(model(rows));
                snapshot(&u,"fans");
                u.set_iris(true);
                snapshot(&u,"iris-overview");
                u.set_iris(false);
                u.set_rows(original);
                pointer(&u,56.,149.,true);
                assert_eq!(u.get_naming(),1);
                u.set_draft_name("Front radiator intake 01".into());
                snapshot(&u,"rename");
                pointer(&u,202.,133.,true);
                assert_eq!(u.get_naming(),-1);
                assert_eq!(u.get_panel(),0);
                assert_eq!(u.get_rows().row_data(1).unwrap().name,"Front radiator intake 01");
                snapshot(&u,"long-name");
                u.invoke_rename(1,"Front intake".into());
                pointer(&u, 250., 178., true);
                assert_eq!(u.get_panel(),0);
                assert_eq!(u.get_pending(),1);assert_eq!(u.get_speed(),70);
                assert!(!u.get_dirty());
                snapshot(&u,"inline");
                for (key,expected) in [(slint::platform::Key::RightArrow,71),(slint::platform::Key::LeftArrow,70)]{
                    u.window().dispatch_event(slint::platform::WindowEvent::KeyPressed{text:key.into()});
                    u.window().dispatch_event(slint::platform::WindowEvent::KeyReleased{text:key.into()});
                    assert_eq!(u.get_speed(),expected);
                }
                u.set_pinned(0);
                u.window().dispatch_event(slint::platform::WindowEvent::KeyPressed{text:slint::platform::Key::Escape.into()});
                u.window().dispatch_event(slint::platform::WindowEvent::KeyReleased{text:slint::platform::Key::Escape.into()});
                assert_eq!((u.get_plot(),u.get_pending()),(-1,1));
                pointer(&u,313.,27.,true);
                assert_eq!(u.get_panel(),3);
                pointer(&u,32.,28.,true);
                assert_eq!((u.get_pending(),u.get_speed()),(1,70));
                pointer(&u,337.,145.,true);
                assert_eq!((u.get_panel(),u.get_mode(),u.get_speed()),(1,1,70));
                pointer(&u,252.,375.,true);
                assert_eq!(u.get_panel(),0);
                pointer(&u,250.,178.,true);
                pointer(&u,245.,490.,true);
                assert_eq!(u.get_pending(),-1);
                pointer(&u,337.,145.,true);
                assert_eq!(u.get_panel(), 1);
                assert_eq!(u.get_speed(), 56);
                assert!(!u.get_dirty());
            }
            2 => {
                u.invoke_saved_action(0,0);
                u.set_profile_name("Quiet".into());
                u.invoke_saved_action(1,0);
                snapshot(&u,"saved-profile");
                for name in ["Streaming","Night","Gaming","Office","Front radiator intake 01"] {
                    u.set_profile_name(name.into());
                    u.invoke_saved_action(1,0);
                }
                snapshot(&u,"many-profiles");
                u.invoke_saved_action(3,1);
                assert_eq!(u.get_saved_names().row_count(),5);
                u.set_speed(82);
                u.invoke_saved_action(2,0);
                assert_eq!(u.get_speed(),56);
                assert!(!u.get_dirty());
                u.set_mode(2);
                u.invoke_adjust(1, 49);
            }
            3 => {
                u.set_panel(0);
                u.invoke_edit(1);
                assert_eq!(u.get_mode(), 1);
                assert_eq!(u.get_speed(), 56);
                u.set_speed(77);
                u.invoke_apply();
                assert!(u.get_dirty());
                u.invoke_action(7, "".into());
                assert!(!u.get_dirty());
                u.invoke_edit(1);
                assert_eq!(u.get_speed(), 56);
                u.invoke_plan(0,0);
                snapshot(&u,"profiles-gaming");
                u.invoke_plan(1,3);
                assert_eq!(u.get_plan_title(),"Gaming");
                snapshot(&u,"gaming-review");
                u.invoke_plan(0,0);
                pointer(&u,315.,85.,true);
                assert_eq!(u.get_panel(),17);
                u.set_plan_name("Workday".into());
                u.invoke_plan(5,0);
                assert_eq!(u.get_panel(),15);
                assert_eq!(u.get_applied_name(),"Workday");
                assert!(!u.get_dirty());
                u.invoke_plan(0,0);
                snapshot(&u,"saved-current");
                u.invoke_plan(1,1);
                snapshot(&u,"plan-demo");
                u.invoke_plan(2,2);
                u.set_curved(true);
                snapshot(&u,"plan-edit");
                u.invoke_compare();assert!(u.get_comparing());
                pointer(&u,252.,132.,false);
                snapshot(&u,"fan-history");
                u.set_comparing(false);
                u.invoke_plan(3,0);
                u.set_panel(2);
            }
            4 => {
                // Show the tray settings in the simulated window without
                // registering a real second tray icon.
                let mut app = inspection.borrow_mut();
                app.tray = true;
                app.sync(&u);
                app.tray = false;
                u.set_panel(3);
            }
            5 => {
                u.invoke_action(11, "Test profile".into());
                assert_eq!(u.get_active(), 4);
                u.invoke_action(12, "Renamed".into());
                assert_eq!(u.get_profiles().row_data(4).unwrap(), "Renamed");
                u.invoke_action(13, "".into());
                assert_eq!(u.get_profiles().row_count(), 4);
                u.invoke_option(1, 0);
                assert!(u.get_fahrenheit());
                u.set_panel(0);
                u.invoke_option(1, 0);
                u.window()
                    .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                        position: slint::LogicalPosition::new(47., 143.),
                    });
            }
            6 => {
                let mut a = inspection.borrow_mut();
                a.monitor.sample(66.);
                a.monitor.draw(&u, &a.c, &a.profile);
            }
            7 => {
                u.set_selected(4);
                u.set_gpu_range("Unavailable".into());
                u.set_panel(5);
            }
            8 => {
                {
                    let mut a = inspection.borrow_mut();
                    let a = &mut *a;
                    a.monitor = monitor::Monitor::new(true);
                    a.monitor.sample(68.);
                    a.monitor.regulate(68., &a.profile);
                    a.sync(&u);
                    a.edit(&u, 1);
                }
                u.set_demo(false);
                u.set_floor_pct(40);
                u.set_speed(40);
                u.set_mode(1);
                assert_eq!(u.get_minimum(), 40);
            }
            9 => {
                u.set_stage(-2);
                u.set_panel(6);
            }
            10 => {
                u.set_blocker(2);
                u.set_blocked("Switch Rear exhaust to System first. Review the change, then click Apply.".into());
                snapshot(&u,"blocked");
                u.set_blocker(-1);
                u.set_blocked("".into());
                u.set_stage(3);
                u.set_trial_rpm(512);
                u.set_trial_duty(30);
            }
            11 => {
                u.set_restored_mode("System control restored".into());
                for (name,stage,stable,floor) in [
                    ("minimum",7,30,35), ("all-steps",6,20,25), ("no-stable",7,0,40)
                ] {
                    let (title,body)=monitor::calibration_result(stage,stable,floor);
                    u.set_stage(stage);
                    u.set_result_title(title.into());
                    u.set_result(body.into());
                    snapshot(&u,name);
                }
                u.set_stage(3);
                inspection.borrow_mut().monitor.calibrating = Some(1);
                u.invoke_action(31, "".into());
                assert!(inspection.borrow().monitor.calibrating.is_none());
                assert_eq!(u.get_panel(), 0);
                u.set_floor_pct(25);
                u.set_speed(30);
                u.set_panel(7);
            }
            12 => {
                u.set_mode(2);
                u.set_panel(1);
                u.invoke_adjust(0, 30);
                u.set_curved(true);
            }
            13 => {
                // Verify every secondary control without applying the preview.
                let original=u.get_sensor();
                assert_eq!(original,0);
                pointer(&u,87.,134.,true);
                assert!(u.get_source_open());
                snapshot(&u,"source-menu");
                pointer(&u,84.,221.,true);
                assert_eq!(u.get_sensor(),1);
                assert!(!u.get_source_open());
                pointer(&u,367.,134.,true);
                assert!(!u.get_curved());
                pointer(&u,400.,160.,false);
            }
            14 => {
                pointer(&u,367.,134.,true);
                assert!(u.get_curved());
                pointer(&u,87.,134.,true);
                u.window().dispatch_event(slint::platform::WindowEvent::KeyPressed{text:slint::platform::Key::Escape.into()});
                u.window().dispatch_event(slint::platform::WindowEvent::KeyReleased{text:slint::platform::Key::Escape.into()});
                assert!(!u.get_source_open());
                assert_eq!(u.get_panel(),1);
                pointer(&u,365.,41.,true);
                assert!(u.get_comparing());
                u.set_comparing(false);
                pointer(&u, 400., 160., false);
                u.set_iris(true);
            }
            15 => {
                u.set_sensor(0);
                u.set_demo(true);
                u.set_panel(0);
                step=17;
                u.invoke_option(13, 1);
                assert!(u.get_iris());
                u.invoke_option(1, 0);
            }
            18 => {
                u.set_panel(3);
                u.set_page(1);
            }
            19 => u.set_page(2),
            20 => u.set_panel(9),
            21 => {
                u.set_panel(0);

                {
                    let mut a = inspection.borrow_mut();
                    for n in 69..130 {
                        a.monitor.sample(n as f64);
                    }
                    a.monitor.draw(&u, &a.c, &a.profile);
                }
                u.set_pinned(0);
            }
            22 => {
                u.set_pinned(-1);
                u.set_loading("Connecting to sensors…".into());
            }
            23 => u.set_loading("".into()),
            24 => {
                let saved_rows=u.get_rows();
                let mut rows=Vec::new();
                for i in 0..24 {
                    let mut fan=saved_rows.row_data(i%5).unwrap();
                    fan.name=format!("Radiator fan {}",i+1).into();
                    rows.push(fan);
                }
                u.set_rows(model(rows));
                snapshot(&u,"long-list");
                u.set_rows(saved_rows);
                u.set_demo(false);
                u.set_failed(true);
                u.set_connected(false);
                u.set_issue("FanControl is running. To use Aspa for fan control, close FanControl and select Reconnect.".into());
                let rows=u.get_rows();
                u.set_rows(model(vec![Row{name:"GPU fan 1".into(),mode:"Device".into(),rpm:"0 rpm".into(),level:"0%".into(),..Default::default()}]));
                snapshot(&u,"conflict");
                u.set_rows(rows);u.set_failed(false);u.set_issue("".into());
            }
            25 => {
                u.set_panel(3);u.set_page(2);snapshot(&u,"hardware");
                u.set_observing(true);
                u.set_issue("Shared RPM from LibreHardwareMonitor. Speed control is unavailable on this configuration.".into());
                snapshot(&u,"read-only-hardware");
                u.set_observing(false);u.set_issue("".into());
                u.set_panel(0);
                u.set_demo(true);

                pointer(&u, 175., 27., false);
            }
            26 => {
                assert_eq!(u.get_plot(), 0);
                pointer(&u, 197., 110., false);
            }
            27 => {
                assert_eq!(u.get_plot(), 0);
                pointer(&u, 250., 27., false);
            }
            28 => {
                assert_eq!(u.get_plot(), 1);
                pointer(&u, 250., 27., true);
                assert_eq!(u.get_pinned(), 1);
                pointer(&u, 250., 27., true);
                assert_eq!(u.get_plot(), -1);
                u.invoke_option(8,1);
                pointer(&u,175.,27.,false);
                assert_eq!(u.get_plot(),-1);
                pointer(&u,175.,27.,true);
                assert_eq!(u.get_plot(),0);
                u.invoke_option(8,2);
                pointer(&u,250.,27.,true);
                assert_eq!(u.get_plot(),-1);
                u.invoke_option(8,0);
            }
            _ => {
                u.set_demo(true);

                u.set_panel(8);
                u.invoke_action(32, "".into());
                assert!(inspection.borrow().profile.fans.iter().all(|f| f.mode == 0));
                board::check_session(&u);
                u.set_connected(false);
                u.set_panel(0);
                u.invoke_action(7, "".into());
                u.set_panel(0);
                assert!(!u.get_dirty());
            }
        }
    });
}

// Standalone NVIDIA check: no App, board connection, tray, settings file or simulation.
pub fn gpu_check() -> Result<(), slint::PlatformError> {
    let u = Aspa::new()?;
    let c = Config::default();
    let mut monitor = monitor::Monitor::new(false);
    let timer = Timer::default();
    let weak = u.as_weak();
    let start = Instant::now();
    let mut captured = false;
    timer.start(TimerMode::Repeated, Duration::from_millis(500), move || {
        let u = weak.unwrap();
        let t = start.elapsed().as_secs_f64();
        let details = (4.0..9.0).contains(&t);
        if let Some(g) = monitor.device.as_mut() {
            g.details(details)
        }
        monitor.sample(t);
        monitor.draw(&u, &c, &c.profiles[0]);
        assert!(monitor.board.is_none());
        if details {
            u.set_selected(0);
            u.set_gpu_range(
                monitor
                    .device
                    .as_ref()
                    .and_then(|g| g.limits)
                    .map_or_else(
                        || "Unavailable".to_owned(),
                        |(lo, hi)| format!("{lo}–{hi}%"),
                    )
                    .into(),
            );
            u.set_panel(5);
            if t > 7.0 && !captured {
                assert!(u.get_activity().ends_with(" W"));
                snapshot(&u, "gpu-read-only");
                captured = true;
            }
        } else {
            u.set_panel(0);
        }
        if t > 13. {
            assert!(captured);
            let _ = slint::quit_event_loop();
        }
    });
    u.show()?;
    windows::round_corners(u.window());
    slint::run_event_loop_until_quit()
}
