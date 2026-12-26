//! Monitoring-only fallback. No privileged helper, board commands or guessed channels.
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use windows_sys::{Win32::System::Registry::*, core::w};
const OFFLINE: &str = "No shared fan readings. For read-only RPM, run LibreHardwareMonitor with WMI enabled, then reconnect.";
type Fans = Vec<(String, i32)>;
fn supported(product: &str) -> bool {
    product == "MPG B550 GAMING PLUS (MS-7C56)"
}
pub fn validated_board() -> bool {
    let mut buf = [0u16; 256];
    let mut bytes = size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            w!("BaseBoardProduct"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return false;
    }
    let product =
        String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())]);
    supported(&product)
}

fn parse(line: &str) -> Option<Fans> {
    let mut fans = Vec::new();
    for record in line
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("RPM\t")?
        .split('\t')
    {
        let (rpm, name) = record.split_once(':')?;
        let rpm = rpm.parse::<i32>().ok()?;
        if !(0..=100000).contains(&rpm)
            || name.trim().is_empty()
            || name.chars().any(char::is_control)
            || name.chars().count() > 48
            || fans.len() >= 64
        {
            return None;
        }
        fans.push((name.to_string(), rpm));
    }
    Some(fans)
}

pub struct Observer {
    data: Receiver<(Instant, Fans)>,
    _stop: mpsc::Sender<()>,
    pub fans: Fans,
    last: Instant,
    pub failed: bool,
}
impl Observer {
    pub fn start() -> Self {
        let (tx, data) = mpsc::sync_channel(1);
        let (stop, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("aspa-monitor".into())
            .spawn(move || {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let Ok(mut child) = Command::new(exe.with_file_name("Aspa.Sensors.exe"))
                    .arg("--observe")
                    .creation_flags(0x08000000)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    return;
                };
                let mut input = child.stdin.take().unwrap();
                let mut output = BufReader::new(child.stdout.take().unwrap());
                let mut line = String::new();
                loop {
                    line.clear();
                    if input.write_all(&[1]).is_err() || output.read_line(&mut line).is_err() {
                        break;
                    }
                    let Some(fans) = parse(&line) else { break };
                    if tx.try_send((Instant::now(), fans)).is_err()
                        || rx.recv_timeout(Duration::from_secs(2))
                            != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
                drop(input);
                let _ = child.wait();
            });
        Self {
            data,
            _stop: stop,
            fans: vec![],
            last: Instant::now(),
            failed: false,
        }
    }
    pub fn poll(&mut self) -> &'static str {
        if !self.failed {
            match self.data.try_recv() {
                Ok((stamp, fans)) => {
                    self.last = stamp;
                    self.fans = fans;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.failed = true,
                _ => (),
            }
            if self.last.elapsed() > Duration::from_secs(6) {
                self.failed = true
            }
        }
        if self.failed {
            self.fans.clear();
            OFFLINE
        } else if self.fans.is_empty() {
            ""
        } else {
            "Shared RPM from LibreHardwareMonitor. Speed control is unavailable on this configuration."
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_board_only() {
        assert!(supported("MPG B550 GAMING PLUS (MS-7C56)"));

        for board in ["", "MS-7C56", "B550", "ASUS", "MS-7C56 rev2"] {
            assert!(!supported(board))
        }
    }
    #[test]
    fn monitoring_never_accepts_control_or_invalid_speeds() {
        assert_eq!(
            parse("RPM\t0:Fan 1\t1200:CPU: A\n").unwrap(),
            vec![("Fan 1".into(), 0), ("CPU: A".into(), 1200)]
        );
        for s in [
            "set 60 40 40",
            "RPM\t",
            "RPM\t-1:Fan",
            "RPM\t100001:Fan",
            "RPM\t0:",
            "OFFLINE",
        ] {
            assert!(parse(s).is_none())
        }
    }
}
