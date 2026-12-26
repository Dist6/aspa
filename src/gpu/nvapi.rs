//! NVAPI x64, read only. Only use this path for one NVIDIA GPU with valid
//! per-fan status. Multiple GPUs can be enumerated differently by NVML.
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::*,
};

type Device = *mut c_void;
type Action = unsafe extern "C" fn() -> i32;
type Query = unsafe extern "C" fn(Device, *mut u32) -> i32;
type Thermal = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;

struct Session {
    lib: HMODULE,
    unload: Option<Action>,
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            if let Some(unload) = self.unload {
                unload();
            }
            FreeLibrary(self.lib);
        }
    }
}

pub struct Nvapi {
    _session: Session,
    device: Device,
    thermal: Thermal,
    load: Query,
    status: Query,
    ids: Vec<u32>,
    pub limits: (u32, u32),
}

// NV_GPU_CLIENT_FAN_COOLERS_STATUS v1 (driver extension, as used by
// LibreHardwareMonitor). Header of 10 DWORDs, 32 records of 13 DWORDs.
const WORDS: usize = 10 + 32 * 13;
fn records(data: &[u32; WORDS]) -> Option<&[[u32; 13]]> {
    let count = data[1] as usize;
    if !(1..=32).contains(&count) {
        return None;
    }
    let rows = &data[10..].as_chunks::<13>().0[..count];
    for (i, row) in rows.iter().enumerate() {
        if row[1] > 100_000
            || row[2] > row[3]
            || row[3] > 100
            || row[4] > 100
            || rows[..i].iter().any(|v| v[0] == row[0])
        {
            return None;
        }
    }
    Some(rows)
}
fn core_temperature(data: &[u32; 17]) -> Option<i32> {
    let count = data[1] as usize;
    if !(1..=3).contains(&count) {
        return None;
    }
    data[2..]
        .chunks_exact(5)
        .take(count)
        .find(|v| v[4] == 1)
        .map(|v| v[3] as i32)
        .filter(|v| (1..130).contains(v))
}
impl Nvapi {
    pub fn open() -> Option<Self> {
        // IDs for initialization, enumeration, thermal and P-states are from
        // NVIDIA nvapi_interface.h. Resolve every required query before use.
        unsafe {
            let lib = LoadLibraryExW(
                windows_sys::core::w!("nvapi64.dll"),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if lib.is_null() {
                return None;
            }
            let mut session = Session { lib, unload: None };
            let query: unsafe extern "C" fn(u32) -> *const () = std::mem::transmute(
                GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr().cast())?,
            );
            macro_rules! resolve {
                ($id:expr,$ty:ty) => {{
                    let ptr = query($id);
                    if ptr.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*const (), $ty>(ptr)
                }};
            }
            let unload = resolve!(0xd22bdd7e, Action);
            if resolve!(0x0150e828, Action)() != 0 {
                return None;
            }
            session.unload = Some(unload);
            let mut devices = [null_mut(); 64];
            let mut count = 0;
            let enumerate = resolve!(
                0xe5ac921f,
                unsafe extern "C" fn(*mut Device, *mut u32) -> i32
            );
            if enumerate(devices.as_mut_ptr(), &mut count) != 0
                || count != 1
                || devices[0].is_null()
            {
                return None;
            }
            let mut gpu = Self {
                _session: session,
                device: devices[0],
                thermal: resolve!(0xe3640a56, Thermal),
                load: resolve!(0x60ded2ed, Query),
                status: resolve!(0x35aed5e8, Query),
                ids: Vec::new(),
                limits: (0, 0),
            };
            gpu.temperature()?;
            let data = gpu.read_status()?;
            let rows = records(&data)?;
            gpu.limits = (rows[0][2], rows[0][3]);
            if rows.iter().any(|v| (v[2], v[3]) != gpu.limits) {
                return None;
            }
            gpu.ids = rows.iter().map(|v| v[0]).collect();
            Some(gpu)
        }
    }
    fn read_status(&self) -> Option<[u32; WORDS]> {
        let mut data = [0; WORDS];
        data[0] = (1 << 16) | size_of_val(&data) as u32;
        (unsafe { (self.status)(self.device, data.as_mut_ptr()) } == 0).then_some(data)
    }

    pub fn fans(&self) -> Vec<(Option<i32>, Option<i32>)> {
        let data = self.read_status();
        let rows = data.as_ref().and_then(records).unwrap_or_default();
        self.ids
            .iter()
            .map(|id| {
                rows.iter()
                    .find(|v| v[0] == *id)
                    .map_or((None, None), |v| (Some(v[1] as i32), Some(v[4] as i32)))
            })
            .collect()
    }
    pub fn temperature(&self) -> Option<i32> {
        let mut data = [0; 17];
        data[0] = (2 << 16) | size_of_val(&data) as u32;
        if unsafe { (self.thermal)(self.device, 15, data.as_mut_ptr()) } != 0 {
            return None;
        }
        core_temperature(&data)
    }
    pub fn load(&self) -> Option<u32> {
        let mut data = [0; 18];
        data[0] = (1 << 16) | size_of_val(&data) as u32;
        (unsafe { (self.load)(self.device, data.as_mut_ptr()) } == 0
            && data[2] & 1 != 0
            && data[3] <= 100)
            .then_some(data[3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bad_status_keep_real_zero() {
        let mut a = [0; WORDS];
        assert!(records(&a).is_none());
        a[1] = 2;
        a[10] = 1;
        a[23] = 2;
        a[12] = 30;
        a[13] = 100;
        assert_eq!(records(&a).unwrap()[0][4], 0);
        a[23] = 1;
        assert!(records(&a).is_none());
        a[23] = 2;
        a[14] = 101;
        assert!(records(&a).is_none());
        a[1] = 33;
        assert!(records(&a).is_none());
    }
    #[test]
    fn only_valid_core_sensor() {
        let mut a = [0; 17];
        a[1] = 2;
        a[5] = 77;
        a[6] = 2;
        a[10] = 38;
        a[11] = 1;
        assert_eq!(core_temperature(&a), Some(38));
        a[10] = u32::MAX;
        assert_eq!(core_temperature(&a), None);
        a[1] = 4;
        assert!(core_temperature(&a).is_none());
    }
}
