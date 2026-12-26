//! Scheduled and manual, read-only GitHub release checks. Never launch a downloaded asset.
use crate::*;
use std::sync::{Arc, Mutex};
use std::{
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let p = parts.next()?;
        if !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = p.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}
type Version = [u32; 3];
fn newest(tags: &[String]) -> Result<Option<Version>, ()> {
    if tags.is_empty() {
        return Ok(None);
    }
    tags.iter()
        .filter_map(|s| version(s))
        .max()
        .map(Some)
        .ok_or(())
}
fn status(latest: Option<Version>) -> String {
    let Some(v) = latest else {
        return "No stable releases yet.".into();
    };
    if v > version(env!("CARGO_PKG_VERSION")).unwrap() {
        format!("Aspa {}.{}.{} is available", v[0], v[1], v[2])
    } else {
        "You’re up to date".into()
    }
}
const GH: &str = r"C:\Program Files\GitHub CLI\gh.exe";
fn check() -> Result<Option<Version>, ()> {
    if std::path::Path::new(GH).is_file()
        && let Ok(r) = query(true)
    {
        return Ok(r);
    }
    query(false)
}
fn query(private: bool) -> Result<Option<Version>, ()> {
    let mut cmd = if private {
        let mut c = Command::new(GH);
        c.env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .args([
                "release",
                "list",
                "--repo",
                "github.com/Dist6/aspa",
                "--exclude-drafts",
                "--exclude-pre-releases",
                "--limit",
                "30",
                "--json",
                "tagName",
            ]);
        c
    } else {
        let mut c = Command::new(r"C:\Windows\System32\curl.exe");
        c.args([
            "-q",
            "--silent",
            "--max-time",
            "9",
            "--max-filesize",
            "1048576",
            "--user-agent",
            "Aspa-Updates",
            "https://api.github.com/repos/Dist6/aspa/releases?per_page=30",
        ]);
        c
    };

    let Ok(mut child) = cmd
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return Err(());
    };
    let mut pipe = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = vec![];
        let _ = (&mut pipe).take(1_048_577).read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(exit)) if exit.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(13) => {
                std::thread::sleep(Duration::from_millis(80))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(());
            }
        }
    }
    let bytes = reader.join().unwrap_or_default();
    let Ok(rows) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else {
        return Err(());
    };
    let mut tags = vec![];
    for row in rows {
        if !private && (row["prerelease"] != false || row["draft"] != false) {
            continue;
        }
        let Some(tag) = row[if private { "tagName" } else { "tag_name" }].as_str() else {
            return Err(());
        };
        tags.push(tag.to_string());
    }
    newest(&tags)
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Record {
    checked: u64,
    latest: Option<Version>,
    notified: Option<Version>,
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn due(checked: u64, at: u64) -> bool {
    checked == 0 || checked > at || at - checked >= 86400
}
fn available(latest: Option<Version>) -> bool {
    latest > version(env!("CARGO_PKG_VERSION"))
}
fn present(u: &Aspa, record: &Record) {
    if record.checked != 0 {
        u.set_update_status(status(record.latest).into());
        u.set_update_available(available(record.latest));
    }
}
fn start(u: &Aspa, cache: Arc<Mutex<Record>>, tray: Option<isize>, automatic: bool) {
    if u.get_checking() {
        return;
    }
    u.set_checking(true);
    let weak = u.as_weak();
    let notified = cache.lock().unwrap().notified;

    std::thread::spawn(move || {
        let result = check().map(|latest| {
            let notify = available(latest) && latest > notified;
            let record = Record {
                checked: now(),
                latest,
                notified: if notify { latest } else { notified },
            };
            let _ = model::save(
                &Config::path().with_file_name("release-check.json"),
                &record,
            );
            (record, notify)
        });
        let _ = weak.upgrade_in_event_loop(move |u| {
            u.set_checking(false);
            if let Ok((record, notify)) = result {
                present(&u, &record);
                *cache.lock().unwrap() = record;
                if notify
                    && automatic
                    && u.get_auto_updates()
                    && let Some(hwnd) = tray
                {
                    windows::notify_update(hwnd);
                }
            } else {
                u.set_update_status(
                    "Couldn’t check GitHub. Check your connection and repository access.".into(),
                );
            }
        });
    });
}
pub fn bind(u: &Aspa, tray: Option<isize>, live: bool) -> Timer {
    let cache = Arc::new(Mutex::new(if live {
        model::read_json(&Config::path().with_file_name("release-check.json")).unwrap_or_default()
    } else {
        Record::default()
    }));
    present(u, &cache.lock().unwrap());
    let weak = u.as_weak();
    let manual = cache.clone();
    u.on_check_updates(move || {
        if let Some(u) = weak.upgrade() {
            start(&u, manual.clone(), tray, false)
        }
    });
    let timer = Timer::default();
    if live {
        let weak = u.as_weak();
        let attempt = std::cell::Cell::new(None);
        timer.start(TimerMode::Repeated, Duration::from_secs(60), move || {
            let Some(u) = weak.upgrade() else { return };
            if u.get_auto_updates()
                && !u.get_checking()
                && u.get_loading().is_empty()
                && due(cache.lock().unwrap().checked, now())
                && attempt
                    .get()
                    .is_none_or(|last: Instant| last.elapsed() >= Duration::from_secs(3600))
            {
                attempt.set(Some(Instant::now()));
                start(&u, cache.clone(), tray, true);
            }
        });
    }
    u.on_releases(|| {
        let url: Vec<u16> = "https://github.com/Dist6/aspa/releases"
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            );
        }
    });
    timer
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daily_schedule() {
        assert!(due(0, 1));
        assert!(!due(1, 86400));
        assert!(due(1, 86401));
        assert!(due(50, 49));
        assert!(!available(None));
        assert_eq!(
            newest(&["v2.9.8".into(), "v2.10.2".into(), "v4.0.0-beta".into()]),
            Ok(Some([2, 10, 2]))
        );
    }
    #[test]
    fn stable_only() {
        assert!(version("v1.2.3-beta").is_none());
        assert!(version("1.2.3.4").is_none());
        assert!(version("v1.10.0") > version("1.9.9"));
        assert!(status(None).contains("No stable"));
        assert!(status(newest(&["v99.1.2".into()]).unwrap()).contains("available"));
    }
    #[test]
    #[ignore = "Manual GitHub metadata check"]
    fn check_remote() {
        let s = status(check().unwrap());
        println!("{s}");
        assert!(!s.contains("Couldn’t"));
    }
}
