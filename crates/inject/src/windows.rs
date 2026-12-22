use std::ffi::c_void;
use std::mem;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use patchit::agent::{self, Init};
use patchit::jni::JavaVM;
use patchit::jni::sys::{self, JNI_OK, jint, jsize};
use patchit::{Error, Result};
use windows_sys::Win32::Foundation::{HINSTANCE, HMODULE, TRUE};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    GetModuleHandleW, GetProcAddress,
};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::core::{BOOL, s, w};

/// How long to wait for the JVM, for a DLL loaded while the game is still starting.
const JVM_TIMEOUT: Duration = Duration::from_secs(60);
const JVM_POLL: Duration = Duration::from_millis(100);

type GetCreatedJavaVms =
    unsafe extern "system" fn(vms: *mut *mut sys::JavaVM, len: jsize, count: *mut jsize) -> jint;

/// Called by Windows with the loader lock held: only starts the thread that does the work.
#[unsafe(no_mangle)]
extern "system" fn DllMain(_dll: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        pin();
        // Without the thread the library is of no use: fail to load.
        let started = thread::Builder::new()
            .name("liquidbounce".into())
            .spawn(run)
            .is_ok();
        return started.into();
    }
    TRUE
}

/// Keeps the library loaded until the process exits, even if the injector frees it: the
/// patched classes call into it.
fn pin() {
    let mut module: HMODULE = ptr::null_mut();
    // Safety: with `FROM_ADDRESS`, the name is any address inside of the module.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            pin as *const () as *const u16,
            &mut module,
        );
    }
}

fn run() {
    match start() {
        Ok(Some(init)) => eprintln!(
            "[liquidbounce] started, patched {} loaded class(es)",
            init.retransformed
        ),
        Ok(None) => eprintln!("[liquidbounce] already running"),
        Err(e) => eprintln!("[liquidbounce] error: {e}"),
    }
}

/// `None` if the client already runs in this process.
fn start() -> Result<Option<Init>> {
    let vm = wait_for_jvm()?;
    // Safety: the JVM of this process; it lives until the process exits.
    let vm = unsafe { JavaVM::from_raw(vm) };
    let init = vm.attach_current_thread(|env| agent::init(env, "", minecraft::setup))?;
    Ok(init.started.then_some(init))
}

fn wait_for_jvm() -> Result<*mut sys::JavaVM> {
    let deadline = Instant::now() + JVM_TIMEOUT;
    loop {
        if let Some(vm) = find_jvm()? {
            return Ok(vm);
        }
        if Instant::now() >= deadline {
            return Err(Error::msg("no JVM in this process; is it Minecraft?"));
        }
        thread::sleep(JVM_POLL);
    }
}

/// The JVM of this process, `None` until it is created.
fn find_jvm() -> Result<Option<*mut sys::JavaVM>> {
    // Safety: a NUL terminated name. The JVM never unloads its library.
    let jvm = unsafe { GetModuleHandleW(w!("jvm.dll")) };
    if jvm.is_null() {
        return Ok(None);
    }
    // Safety: a loaded module and a NUL terminated name.
    let get_vms = unsafe { GetProcAddress(jvm, s!("JNI_GetCreatedJavaVMs")) }
        .ok_or_else(|| Error::msg("jvm.dll has no JNI_GetCreatedJavaVMs"))?;
    // Safety: the signature in jni.h.
    let get_vms: GetCreatedJavaVms = unsafe { mem::transmute(get_vms) };
    let mut vm = ptr::null_mut();
    let mut count = 0;
    // Safety: room for the one JVM a process can have.
    let status = unsafe { get_vms(&mut vm, 1, &mut count) };
    if status != JNI_OK {
        return Err(Error::msg(format!("JNI_GetCreatedJavaVMs: error {status}")));
    }
    Ok((count > 0).then_some(vm))
}
