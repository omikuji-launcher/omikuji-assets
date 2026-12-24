// basically catgirl's work. she's op at this this is just a copycat
#![windows_subsystem = "windows"]

use std::env;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::{self, Command};
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE,
    UnmapViewOfFile,
};

const DEFAULT_SIZE: usize = 0x800;

struct Mapping {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Mapping {
    fn create(name: &str, size: usize, data: &[u8]) -> Result<Self, String> {
        if data.len() >= size {
            return Err(format!("{} bytes do not fit in {size}", data.len()));
        }
        let wide: Vec<u16> = OsStr::new(name).encode_wide().chain([0]).collect();
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                ptr::null(),
                PAGE_READWRITE,
                0,
                size as u32,
                wide.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(format!(
                "CreateFileMappingW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, size) };
        if view.Value.is_null() {
            let error = std::io::Error::last_os_error();
            unsafe { CloseHandle(handle) };
            return Err(format!("MapViewOfFile failed: {error}"));
        }
        unsafe { ptr::copy_nonoverlapping(data.as_ptr(), view.Value.cast::<u8>(), data.len()) };
        Ok(Self { handle, view })
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}

fn main() {
    let mut args = env::args_os().skip(1);
    let Some(program) = args.next() else {
        eprintln!("usage: shmwrap <program> [args...]");
        process::exit(2);
    };

    let mapping = match env::var("SHMWRAP_NAME") {
        Ok(name) => {
            let size = env::var("SHMWRAP_SIZE")
                .ok()
                .and_then(|size| size.parse().ok())
                .unwrap_or(DEFAULT_SIZE);
            let data = env::var("SHMWRAP_DATA").unwrap_or_default();
            match Mapping::create(&name, size, data.as_bytes()) {
                Ok(mapping) => Some(mapping),
                Err(e) => {
                    eprintln!("shmwrap: {name}: {e}");
                    process::exit(1);
                }
            }
        }
        Err(_) => None,
    };

    let mut command = Command::new(program);
    command.args(args);
    if let Some(cwd) = env::var_os("SHMWRAP_CWD") {
        command.current_dir(cwd);
    }
    let code = match command.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!("shmwrap: could not start the program: {e}");
            1
        }
    };
    drop(mapping);
    process::exit(code);
}
