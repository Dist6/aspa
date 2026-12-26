//! Read-only NVML. Resolve only the queries supported by the installed driver.
use std::ffi::c_void;
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::*,
};
#[repr(C)]
#[derive(Default)]
struct Util {
    gpu: u32,
    memory: u32,
}
type Device = *mut c_void;
type Status = i32;
type Query = unsafe extern "C" fn(Device, u32, *mut u32) -> Status;
type Rpm = unsafe extern "C" fn(Device, *mut Speed) -> Status;
type Action = unsafe extern "C" fn() -> Status;
#[repr(C)]
struct Speed {
    version: u32,
    fan: u32,
    value: u32,
}
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
pub struct Nvml {
    _lib: Library,
    device: Device,
    shutdown: Action,
    temp: Query,
    watts: Option<unsafe extern "C" fn(Device, *mut u32) -> Status>,
    load: Option<unsafe extern "C" fn(Device, *mut Util) -> Status>,
    level: Option<Query>,
    rpm: Option<Rpm>,
    pub fans: usize,
    pub limits: Option<(u32, u32)>,
}
impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
        }
    }
}
impl Nvml {
    pub fn open() -> Option<Self> {
        // SAFETY: System32 only. Each symbol has its corresponding NVML C signature.
        unsafe {
            let lib = Library(LoadLibraryExW(
                windows_sys::core::w!("nvml.dll"),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            ));
            if lib.0.is_null() {
                return None;
            }
            macro_rules! sym {
                ($name:expr,$ty:ty) => {
                    GetProcAddress(lib.0, $name.as_ptr().cast()).map(|p| {
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
                    })
                };
            }
            let init = sym!(c"nvmlInit_v2", Action)?;
            let shutdown = sym!(c"nvmlShutdown", Action)?;
            let get = sym!(
                c"nvmlDeviceGetHandleByIndex_v2",
                unsafe extern "C" fn(u32, *mut Device) -> Status
            )?;
            let temp = sym!(c"nvmlDeviceGetTemperature", Query)?;
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            if get(0, &mut device) != 0 {
                shutdown();
                return None;
            }
            let mut count = 0;
            if let Some(f) = sym!(
                c"nvmlDeviceGetNumFans",
                unsafe extern "C" fn(Device, *mut u32) -> Status
            ) {
                if f(device, &mut count) != 0 {
                    count = 0
                }
            }
            let mut gpu = Self {
                device,
                shutdown,
                temp,
                watts: sym!(
                    c"nvmlDeviceGetPowerUsage",
                    unsafe extern "C" fn(Device, *mut u32) -> Status
                ),
                load: sym!(
                    c"nvmlDeviceGetUtilizationRates",
                    unsafe extern "C" fn(Device, *mut Util) -> Status
                ),
                level: sym!(c"nvmlDeviceGetFanSpeed_v2", Query),
                rpm: sym!(c"nvmlDeviceGetFanSpeedRPM", Rpm),
                limits: sym!(
                    c"nvmlDeviceGetMinMaxFanSpeed",
                    unsafe extern "C" fn(Device, *mut u32, *mut u32) -> Status
                )
                .and_then(|get| {
                    let (mut lo, mut hi) = (0, 0);
                    (get(device, &mut lo, &mut hi) == 0 && lo <= hi && hi <= 100)
                        .then_some((lo, hi))
                }),
                fans: count.min(32) as usize,
                _lib: lib,
            };
            if count == 0 && gpu.fan(0) != (None, None) {
                gpu.fans = 1
            }
            Some(gpu)
        }
    }
    fn query(&self, f: Query, index: u32) -> Option<i32> {
        let mut n = 0;
        (unsafe { f(self.device, index, &mut n) } == 0).then_some(n as i32)
    }
    pub fn temperature(&self) -> Option<i32> {
        self.query(self.temp, 0).filter(|n| (1..130).contains(n))
    }
    pub fn milliwatts(&self) -> Option<u32> {
        let mut mw = 0;
        let query = self.watts?;
        (unsafe { query(self.device, &mut mw) } == 0 && mw != u32::MAX).then_some(mw)
    }
    pub fn activity(&self) -> String {
        let mut u = Util::default();
        let watts = self
            .milliwatts()
            .map_or_else(|| "—".into(), |mw| format!("{:.1} W", mw as f32 / 1000.));
        let load = self
            .load
            .filter(|f| unsafe { f(self.device, &mut u) } == 0)
            .map_or_else(|| "—".into(), |_| format!("{}%", u.gpu));
        format!("{load}  ·  {watts}")
    }
    pub fn fan(&self, i: u32) -> (Option<i32>, Option<i32>) {
        let mut speed = Speed {
            version: (1 << 24) | size_of::<Speed>() as u32,
            fan: i,
            value: 0,
        };
        let rpm = self.rpm.and_then(|f| {
            (unsafe { f(self.device, &mut speed) } == 0).then_some(speed.value as i32)
        });
        (rpm, self.level.and_then(|f| self.query(f, i)))
    }
}
