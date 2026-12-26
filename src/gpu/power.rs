//! NVML keeps its large allocation even after shutdown on some drivers.
//! Isolate it while the user is looking at the power field. This process
//! never enters the UI, loads settings or connects to the board.
use super::Nvml;
use std::os::windows::io::AsRawHandle;
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

pub fn serve() {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut request = [0];
    if input.read_exact(&mut request).is_err() || request != [1] {
        return;
    }
    let Some(g) = Nvml::open() else { return };
    while request == [1] {
        let mw = g.milliwatts().unwrap_or(u32::MAX);
        if output
            .write_all(&mw.to_le_bytes())
            .and_then(|_| output.flush())
            .is_err()
            || input.read_exact(&mut request).is_err()
        {
            break;
        }
    }
}

type Reading = Arc<Mutex<Option<(Instant, u32)>>>;
pub struct Details {
    // Dropping the last sender wakes the worker, which closes the child's stdin.
    _stop: mpsc::Sender<()>,
    latest: Reading,
}
impl Details {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let latest = Reading::default();
        let result = latest.clone();
        let _ = std::thread::Builder::new()
            .name("gpu-power".into())
            .spawn(move || {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let Ok(mut child) = Command::new(exe)
                    .arg("--gpu-power-reader")
                    .creation_flags(0x08000000)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                else {
                    return;
                };
                let mut input = child.stdin.take().unwrap();
                let mut output = child.stdout.take().unwrap();
                let mut bytes = [0; 4];
                'poll: loop {
                    if input.write_all(&[1]).is_err() {
                        break;
                    }
                    // A stalled NVIDIA call must not leave an orphan power reader.
                    let sent = Instant::now();
                    loop {
                        let mut available = 0;
                        if unsafe {
                            PeekNamedPipe(
                                output.as_raw_handle(),
                                std::ptr::null_mut(),
                                0,
                                std::ptr::null_mut(),
                                &mut available,
                                std::ptr::null_mut(),
                            )
                        } == 0
                        {
                            break 'poll;
                        }
                        if available >= 4 {
                            break;
                        }
                        if sent.elapsed() > Duration::from_secs(4)
                            || rx.recv_timeout(Duration::from_millis(50))
                                != Err(mpsc::RecvTimeoutError::Timeout)
                        {
                            break 'poll;
                        }
                    }
                    if output.read_exact(&mut bytes).is_err() {
                        break;
                    }
                    let mw = u32::from_le_bytes(bytes);
                    *result.lock().unwrap() = (mw != u32::MAX).then(|| (Instant::now(), mw));
                    if rx.recv_timeout(Duration::from_secs(1))
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
                drop(input);
                drop(output);
                for _ in 0..20 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                // This handle belongs exclusively to the read-only power subprocess.
                let _ = child.kill();
                let _ = child.wait();
            });
        Self { _stop: tx, latest }
    }
    pub fn milliwatts(&self) -> Option<u32> {
        self.latest
            .lock()
            .ok()?
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(3))
            .map(|(_, mw)| mw)
    }
}
