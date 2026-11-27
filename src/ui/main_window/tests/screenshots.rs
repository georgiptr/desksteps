//! Opt-in screenshots of the actual native renderer, using synthetic channels.
use super::*;

#[test]
#[ignore = "Exports public documentation screenshots using inert synthetic snapshots"]
fn native_ui_screenshots_for_readme() {
    use crate::statistics::{Preferences, Session};
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/readme-screenshots");
    std::fs::create_dir_all(&folder).unwrap();
    let mut dashboard = dash("2026-10-23", 30);
    let preferences = Preferences {
        effective: "2026-10-01".into(),
        weight: Some(75.0),
        steps: Some(5000),
        minutes: Some(60.0),
        calories: Some(200.0),
    };
    for (i, day) in dashboard.days.iter_mut().enumerate() {
        day.steps = 1800 + (i as i64 * 613 % 4300);
        day.active_ms = day.steps * 700;
        day.kcal = Some(day.steps as f64 * 0.04);
        day.preferences = preferences.clone();
        day.sessions = 2;
    }
    dashboard.day.steps = 3450;
    dashboard.day.active_ms = 42 * 60_000;
    dashboard.day.kcal = Some(143.0);
    dashboard.day.preferences = preferences;
    dashboard.day.sessions = 2;
    dashboard.day.samples = 2520;
    *dashboard.days.last_mut().unwrap() = dashboard.day.clone();
    dashboard.sessions = [
        ("09:00", "09:25", 2050, 25, 85.0),
        ("11:25", "11:42", 1400, 17, 58.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (start, end, steps, minutes, kcal))| Session {
        id: i as i64 + 1,
        start: format!("2026-10-23T{start}:00Z"),
        end: format!("2026-10-23T{end}:00Z"),
        state: "Closed".into(),
        steps,
        active_ms: minutes * 60_000,
        kcal: Some(kcal),
        ..Default::default()
    })
    .collect();
    let mut initial = view();
    initial.status = "Connected".into();
    initial.selected = Some(0x020000000001);
    initial.selected_name = Some("WalkingPad Z1".into());
    initial.automatic_connection = true;
    initial.recover_gaps = true;
    initial.theme_preference = crate::appearance::ThemePreference::Light;
    // Show the normal Settings controls through inert channels, without registry writes.
    initial.windows_startup_available = true;
    initial.totals.day = dashboard.today.clone();
    initial.totals.recorded_steps = dashboard.day.steps;
    initial.dashboard = Some(dashboard.into());
    let (sender, reader, _raw, _rx) = channels(256, initial.clone());
    unsafe {
        let previous_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let owner = owner();
        let window = create(owner, sender, reader, Rc::new(Cell::new(None))).unwrap();
        let s = state(window);
        SendMessageW(window, UPDATE, None, None);
        let scale = dpi(window) as f32 / 96.0;
        println!("Documentation screenshot DPI: {}", dpi(window));
        for (suffix, width, height) in [("", 860.0, 680.0), ("-narrow", 520.0, 720.0)] {
            SetWindowPos(
                window,
                None,
                0,
                0,
                (width * scale) as i32,
                (height * scale) as i32,
                SWP_NOMOVE | SWP_NOZORDER,
            )
            .unwrap();
            for (page, name) in [
                (Page::Today, "today"),
                (Page::History, "history"),
                (Page::Targets, "targets"),
                (Page::Settings, "settings"),
            ] {
                select_page(window, s, page);
                s.scroll.set([0.0; 5]);
                s.refresh(window);
                capture(window, &folder.join(format!("{name}{suffix}.bmp")));
            }
        }
        SendMessageW(window, WM_CLOSE, None, None);
        let (worker, _commands) = crate::application::testing::inert_worker(initial);
        let compact = crate::ui::compact::Handle::default();
        compact.toggle(owner, &worker).unwrap();
        let compact_window = compact.window().unwrap();
        SendMessageW(compact_window, crate::ui::compact::UPDATE, None, None);
        capture(compact_window, &folder.join("compact.bmp"));
        compact.close();
        worker.join.join().unwrap();
        let _ = DestroyWindow(owner);
        SetThreadDpiAwarenessContext(previous_dpi);
    }
}

unsafe fn capture(window: HWND, path: &std::path::Path) {
    unsafe {
        assert!(
            RedrawWindow(
                Some(window),
                None,
                None,
                RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN
            )
            .as_bool()
        );
        windows::Win32::Graphics::Dwm::DwmFlush().unwrap();
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect).unwrap();
        let (width, height) = (rect.right, rect.bottom);
        let source = GetDC(Some(window));
        let destination = CreateCompatibleDC(Some(source));
        let bitmap = CreateCompatibleBitmap(source, width, height);
        let previous = SelectObject(destination, bitmap.into());
        BitBlt(
            destination,
            0,
            0,
            width,
            height,
            Some(source),
            0,
            0,
            SRCCOPY,
        )
        .unwrap();
        SelectObject(destination, previous);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        assert_eq!(
            GetDIBits(
                destination,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS
            ),
            height
        );
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0),
            "Screenshot is blank"
        );
        let mut bmp = Vec::new();
        bmp.extend(b"BM");
        bmp.extend((54 + pixels.len() as u32).to_le_bytes());
        bmp.extend(0u32.to_le_bytes());
        bmp.extend(54u32.to_le_bytes());
        let header = std::slice::from_raw_parts(
            (&info.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
            40,
        );
        bmp.extend(header);
        bmp.extend(pixels);
        std::fs::write(path, bmp).unwrap();
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(destination);
        ReleaseDC(Some(window), source);
    }
}

#[test]
#[ignore = "Exports native screenshots for visual review; use an isolated offline test"]
fn native_ui_screenshots_of_targets_settings_and_calories() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-screenshots");
    std::fs::create_dir_all(&folder).unwrap();
    let (sender, reader, raw, _rx) = channels(256, view());
    // Model the normal Settings surface without registering any real startup entry.
    raw.lock().unwrap().windows_startup_available = true;
    raw.lock().unwrap().selected = Some(1);
    raw.lock().unwrap().selected_name = Some("Synthetic saved WalkingPad".into());
    raw.lock().unwrap().totals.day = "2026-10-23".into();
    raw.lock().unwrap().status = "Connected; Stopped".into();
    raw.lock().unwrap().connected = true;
    raw.lock().unwrap().candidates = vec![crate::application::Candidate {
        address: 1,
        name: "Synthetic saved WalkingPad".into(),
    }];
    let mut dashboard = dash("2026-10-23", 7);
    for (i, day) in dashboard.days.iter_mut().enumerate() {
        day.steps = if i % 3 == 1 { 0 } else { 1200 + i as i64 * 300 };
    }
    dashboard.day.preferences = crate::statistics::Preferences {
        weight: Some(80.0),
        steps: Some(2000),
        minutes: Some(200.0),
        calories: Some(400.0),
        ..Default::default()
    };
    dashboard.day.steps = 2;
    dashboard.day.active_ms = 120 * 60_000;
    dashboard.day.kcal = Some(120.0);
    dashboard.day.pad_calories.total = Some(60.0);
    raw.lock().unwrap().dashboard = Some(dashboard.into());
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };
        let previous_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let owner = owner();
        let window = create(owner, sender, reader, Rc::new(Cell::new(None))).unwrap();
        let s = state(window);
        SendMessageW(window, UPDATE, None, None);
        let scale = dpi(window) as f32 / 96.0;
        println!("Screenshot DPI: {}", dpi(window));
        for (name, width, height) in [
            ("normal", 800.0, 600.0),
            ("medium", 640.0, 600.0),
            ("narrow", 520.0, 720.0),
        ] {
            SetWindowPos(
                window,
                None,
                0,
                0,
                (width * scale) as i32,
                (height * scale) as i32,
                SWP_NOMOVE | SWP_NOZORDER,
            )
            .unwrap();
            for page in [Page::Targets, Page::Settings, Page::Today, Page::History] {
                s.range.set(7);
                select_page(window, s, page);
                s.scroll.set([0.0; 5]);
                s.refresh(window);
                capture(window, &folder.join(format!("{page:?}-{name}.bmp")));
                match page {
                    Page::Targets => {
                        forms::put_text(s, FIELD_BASE, "1");
                        forms::put_text(s, FIELD_BASE + 1, "-3");
                        activate(window, s, TARGETS_SAVE, false);
                        capture(window, &folder.join(format!("Targets-errors-{name}.bmp")));
                        forms::put_text(s, FIELD_BASE, "80");
                        forms::put_text(s, FIELD_BASE + 1, "2000");
                        s.form.borrow_mut().errors = Default::default();
                        activate(window, s, pages::WEIGHT_LB, false);
                        capture(window, &folder.join(format!("Targets-pounds-{name}.bmp")));
                        activate(window, s, pages::WEIGHT_KG, false);
                    }
                    Page::History => {
                        raw.lock().unwrap().hide_empty_days = true;
                        SendMessageW(window, UPDATE, None, None);
                        capture(window, &folder.join(format!("History-hidden-{name}.bmp")));
                        raw.lock().unwrap().hide_empty_days = false;
                        SendMessageW(window, UPDATE, None, None);
                    }
                    Page::Settings => {
                        raw.lock().unwrap().theme_preference =
                            crate::appearance::ThemePreference::Dark;
                        SendMessageW(window, UPDATE, None, None);
                        capture(window, &folder.join(format!("Settings-dark-{name}.bmp")));
                        raw.lock().unwrap().theme_preference =
                            crate::appearance::ThemePreference::Light;
                        raw.lock().unwrap().startup_error =
                            Some("Cannot enable Windows startup: Access is denied.".into());
                        SendMessageW(window, UPDATE, None, None);
                        capture(
                            window,
                            &folder.join(format!("Settings-startup-error-{name}.bmp")),
                        );
                        {
                            let mut v = raw.lock().unwrap();
                            v.startup_error = None;
                            v.windows_startup = true;
                            v.window_behavior.start_minimized = false;
                            v.window_behavior.minimize_to_tray = true;
                            v.window_behavior.keep_running_on_close = false;
                        }
                        SendMessageW(window, UPDATE, None, None);
                        capture(window, &folder.join(format!("Settings-options-{name}.bmp")));
                        {
                            let mut v = raw.lock().unwrap();
                            v.windows_startup = false;
                            v.window_behavior = Default::default();
                        }
                        SendMessageW(window, UPDATE, None, None);
                        let device = s
                            .scene
                            .borrow()
                            .blocks
                            .iter()
                            .find_map(|(r, b)| {
                                matches!(b, pages::Block::Section("Device")).then_some(r.y)
                            })
                            .unwrap();
                        scroll_by(window, s, device);
                        capture(window, &folder.join(format!("Settings-device-{name}.bmp")));
                        s.scroll.set([0.0; 5]);
                        s.refresh(window);
                        // Controls: Pad default (remote option unavailable), then a set speed.
                        let controls = s
                            .scene
                            .borrow()
                            .blocks
                            .iter()
                            .find_map(|(r, b)| {
                                matches!(b, pages::Block::Section("Controls")).then_some(r.y)
                            })
                            .unwrap();
                        scroll_by(window, s, controls);
                        capture(
                            window,
                            &folder.join(format!("Settings-start-default-{name}.bmp")),
                        );
                        raw.lock().unwrap().start_speed = crate::application::StartSpeed {
                            target: Some(30),
                            remote: true,
                        };
                        SendMessageW(window, UPDATE, None, None);
                        capture(
                            window,
                            &folder.join(format!("Settings-start-set-{name}.bmp")),
                        );
                        raw.lock().unwrap().start_speed = Default::default();
                        SendMessageW(window, UPDATE, None, None);
                        s.scroll.set([0.0; 5]);
                        s.refresh(window);
                        s.form.borrow_mut().shortcut_errors[1] =
                            Some("Shortcuts require at least two of Ctrl, Alt and Shift".into());
                        s.refresh(window);
                        let top = s
                            .scene
                            .borrow()
                            .blocks
                            .iter()
                            .find_map(|(r, b)| {
                                matches!(b, pages::Block::Section("Shortcuts")).then_some(r.y)
                            })
                            .unwrap();
                        scroll_by(window, s, top);
                        capture(window, &folder.join(format!("Settings-errors-{name}.bmp")));
                        s.form.borrow_mut().shortcut_errors = Default::default();
                    }
                    Page::Today => {
                        let mut v = raw.lock().unwrap();
                        let d = std::sync::Arc::make_mut(v.dashboard.as_mut().unwrap());
                        d.day.preferences.weight = None;
                        drop(v);
                        SendMessageW(window, UPDATE, None, None);
                        capture(window, &folder.join(format!("Today-pad-{name}.bmp")));
                        let mut v = raw.lock().unwrap();
                        std::sync::Arc::make_mut(v.dashboard.as_mut().unwrap())
                            .day
                            .preferences
                            .weight = Some(80.0);
                        // Walking at 3 km/h adds time-left estimates to the tiles.
                        v.fresh_speed = Some(3.0);
                        let d = v.dashboard.clone().unwrap();
                        let zone: chrono_tz::Tz = d.timezone.parse().unwrap();
                        let at = chrono::NaiveDate::parse_from_str(&d.today, "%Y-%m-%d")
                            .unwrap()
                            .and_hms_opt(14, 0, 0)
                            .unwrap()
                            .and_local_timezone(zone)
                            .unwrap()
                            .with_timezone(&chrono::Utc);
                        let mut pace = crate::statistics::Pace::new(Some(2.16));
                        for _ in 0..5 {
                            pace.observe(crate::statistics::Reading {
                                speed: Some(3.0),
                                kcal_per_hour: Some(120),
                                ..Default::default()
                            });
                        }
                        v.finishes = Some(crate::application::Finishes {
                            at,
                            times: pace.finishes(&d.day, at),
                        });
                        drop(v);
                        SendMessageW(window, UPDATE, None, None);
                        capture(window, &folder.join(format!("Today-walking-{name}.bmp")));
                        let mut v = raw.lock().unwrap();
                        v.fresh_speed = None;
                        v.finishes = None;
                        drop(v);
                        SendMessageW(window, UPDATE, None, None);
                    }
                }
            }
        }
        SendMessageW(window, WM_CLOSE, None, None);
        // The development-only Simulator panel has a fixed size.
        let (worker, _commands) = crate::application::testing::inert_worker(View {
            development: true,
            no_bluetooth: true,
            ..Default::default()
        });
        let simulator = crate::ui::simulator::Handle::default();
        simulator.open(owner, &worker).unwrap();
        let simulator_window = simulator.window().unwrap();
        capture(simulator_window, &folder.join("Simulator.bmp"));
        simulator.close();
        worker.join.join().unwrap();
        let _ = DestroyWindow(owner);
        SetThreadDpiAwarenessContext(previous_dpi);
    }
    println!("Native screenshots: {}", folder.display());
}

/// Synthetic history: (steps, step target) per day, oldest first, ending on 2026-11-26.
fn target_history(days: &[(i64, Option<i64>)]) -> crate::statistics::Dashboard {
    let mut dashboard = dash("2026-11-26", days.len());
    for (day, &(steps, goal)) in dashboard.days.iter_mut().zip(days) {
        day.steps = steps;
        day.samples = if steps > 0 { 100 } else { 0 };
        day.active_ms = steps * 600;
        day.kcal = Some(steps as f64 * 0.04);
        day.preferences = crate::statistics::Preferences {
            weight: Some(75.0),
            steps: goal,
            ..Default::default()
        };
    }
    dashboard.day = dashboard.days.last().unwrap().clone();
    dashboard.today = "2026-11-26".into();
    dashboard
}

#[test]
#[ignore = "Exports native History chart screenshots for visual review of target lines"]
fn native_ui_screenshots_of_history_target_lines() {
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-screenshots/targets");
    std::fs::create_dir_all(&folder).unwrap();
    let wave = |i: usize| ((i * 2731) % 5200) as i64;
    type Days = Vec<(i64, Option<i64>)>;
    let cases: Vec<(&str, Days)> = vec![
        // Target raised from 8,000 to 10,000 three days ago; best day above both.
        ("raised-best-above", {
            let mut d: Vec<_> = (0..30)
                .map(|i| (if i % 4 == 0 { 0 } else { 3000 + wave(i) }, Some(8000)))
                .collect();
            d[22].0 = 12961;
            for day in &mut d[27..] {
                *day = (9800, Some(10000));
            }
            d
        }),
        // Three targets (6,000, 8,000, 10,000); every day stays below the current one.
        ("three-targets-best-below", {
            (0..30)
                .map(|i| {
                    let goal = match i {
                        0..10 => 6000,
                        10..20 => 8000,
                        _ => 10000,
                    };
                    (2000 + wave(i), Some(goal))
                })
                .collect()
        }),
        // Target turned off today; earlier 8,000 target.
        ("target-off-today", {
            (0..30)
                .map(|i| (2500 + wave(i), if i < 29 { Some(8000) } else { None }))
                .collect()
        }),
        // Close values: 10,000 now, 9,800 before, best day 10,400 (labels dropped).
        ("close-values", {
            let mut d: Vec<_> = (0..30).map(|i| (4000 + wave(i), Some(9800))).collect();
            d[12].0 = 10400;
            d[29] = (6000, Some(10000));
            d
        }),
        // Best day exactly reaches the current target.
        ("best-equals-target", {
            let mut d: Vec<_> = (0..7).map(|i| (3000 + wave(i), Some(8000))).collect();
            d[3].0 = 8000;
            d[6].1 = Some(8000);
            d
        }),
        // No targets at all.
        (
            "no-targets",
            (0..30).map(|i| (1500 + wave(i), None)).collect(),
        ),
        // 90 days, target lowered from 12,000 to 7,500.
        ("90-days-lowered", {
            (0..90)
                .map(|i| {
                    (
                        if i % 6 == 0 { 0 } else { 2000 + wave(i) * 2 },
                        Some(if i < 60 { 12000 } else { 7500 }),
                    )
                })
                .collect()
        }),
    ];
    let (sender, reader, raw, _rx) = channels(256, view());
    raw.lock().unwrap().totals.day = "2026-11-26".into();
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };
        let previous_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let owner = owner();
        let window = create(owner, sender, reader, Rc::new(Cell::new(None))).unwrap();
        let s = state(window);
        SendMessageW(window, UPDATE, None, None);
        let scale = dpi(window) as f32 / 96.0;
        println!("Screenshot DPI: {}", dpi(window));
        for (name, days) in &cases {
            raw.lock().unwrap().dashboard = Some(target_history(days).into());
            let themes: &[crate::appearance::ThemePreference] = if *name == "raised-best-above" {
                &[
                    crate::appearance::ThemePreference::Light,
                    crate::appearance::ThemePreference::Dark,
                ]
            } else {
                &[crate::appearance::ThemePreference::Light]
            };
            for theme in themes {
                raw.lock().unwrap().theme_preference = *theme;
                for (size, width, height) in [
                    ("side", 1500.0, 640.0),
                    ("wide", 1000.0, 640.0),
                    ("narrow", 480.0, 620.0),
                ] {
                    SetWindowPos(
                        window,
                        None,
                        0,
                        0,
                        (width * scale) as i32,
                        (height * scale) as i32,
                        SWP_NOMOVE | SWP_NOZORDER,
                    )
                    .unwrap();
                    s.range.set(days.len() as u32);
                    select_page(window, s, Page::History);
                    SendMessageW(window, UPDATE, None, None);
                    s.scroll.set([0.0; 5]);
                    s.refresh(window);
                    let dark = if *theme == crate::appearance::ThemePreference::Dark {
                        "-dark"
                    } else {
                        ""
                    };
                    capture(window, &folder.join(format!("{name}{dark}-{size}.bmp")));
                }
            }
        }
        SendMessageW(window, WM_CLOSE, None, None);
        let _ = DestroyWindow(owner);
        SetThreadDpiAwarenessContext(previous_dpi);
    }
    println!("Native screenshots: {}", folder.display());
}
