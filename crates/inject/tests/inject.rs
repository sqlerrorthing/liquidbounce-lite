//! Injects the DLL into a JVM that already runs the game's classes, the way injectors do:
//! with a remote thread that calls `LoadLibraryW`. Needs Java 25, like the game; skipped
//! without it (set `JAVA_HOME`).
#![cfg(windows)]

use std::io::{BufRead, BufReader, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use std::{fs, mem, ptr, thread};

use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_READWRITE, VirtualAllocEx};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, INFINITE, WaitForSingleObject,
};
use windows_sys::core::{s, w};

const TIMEOUT: Duration = Duration::from_secs(60);

/// Loaded before the injection. Not every target of the mixins: patching a loaded class
/// verifies it, and the others need the game's libraries for that.
const LOADED: &[&str] = &[
    "net.minecraft.client.player.ClientInput",
    "net.minecraft.client.player.KeyboardInput",
    "net.minecraft.world.food.FoodData",
];

fn java() -> Option<PathBuf> {
    let java = std::env::var_os("JAVA_HOME")
        .map(|home| Path::new(&home).join("bin/java.exe"))
        .unwrap_or_else(|| "java".into());
    let version = Command::new(&java).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&version.stdout).into_owned();
    let major = version.split_whitespace().nth(1)?.split('.').next()?;
    (major.parse::<u32>().ok()? >= 25).then_some(java)
}

fn inject(process: &Child, dll: &Path) {
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    let size = mem::size_of_val(&path[..]);
    let process = process.as_raw_handle();
    // Safety: the process is alive and owned by the test; kernel32 is at the same address
    // in every process.
    unsafe {
        let remote = VirtualAllocEx(process, ptr::null(), size, MEM_COMMIT, PAGE_READWRITE);
        assert!(!remote.is_null());
        assert_ne!(
            WriteProcessMemory(process, remote, path.as_ptr().cast(), size, ptr::null_mut()),
            0
        );
        let load = GetProcAddress(GetModuleHandleW(w!("kernel32.dll")), s!("LoadLibraryW"));
        let thread = CreateRemoteThread(
            process,
            ptr::null(),
            0,
            Some(mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
            >(load.unwrap())),
            remote,
            0,
            ptr::null_mut(),
        );
        assert!(!thread.is_null());
        WaitForSingleObject(thread, INFINITE);
        // The low half of the module's handle.
        let mut module = 0;
        GetExitCodeThread(thread, &mut module);
        assert_ne!(module, 0, "cannot load {}", dll.display());
        CloseHandle(thread);
    }
}

/// Reads lines until one contains `last`, which must come within [`TIMEOUT`].
fn read_until(rx: &mpsc::Receiver<String>, last: &str) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        match rx.recv_timeout(TIMEOUT) {
            Ok(line) => lines.push(line),
            Err(e) => panic!("no `{last}` ({e}) in\n{}", lines.join("\n")),
        }
        if lines.last().unwrap().contains(last) {
            return lines;
        }
    }
}

/// The lines of a pipe, read on another thread so that waiting for one can time out.
fn lines(pipe: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// Kills the game if the test fails.
struct Game(Child);

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

/// Builds the DLL: Cargo does not do it for tests, as they cannot link to it.
/// `LIQUIDBOUNCE_DLL` can name one instead.
fn dll() -> PathBuf {
    if let Some(dll) = std::env::var_os("LIQUIDBOUNCE_DLL") {
        return dll.into();
    }
    let output = Command::new(env!("CARGO"))
        .args(["build", "--package", "inject", "--message-format", "json"])
        .stderr(Stdio::inherit())
        .output()
        .expect("cargo runs");
    assert!(output.status.success(), "the DLL is built");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .find(|file| file.ends_with("liquidbounce.dll"))
        .expect("cargo tells where the DLL is")
}

#[test]
fn patches_a_running_game() {
    let Some(java) = java() else {
        eprintln!("skipping: Java 25 not found (set JAVA_HOME)");
        return;
    };
    let dll = dll();
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("game");
    fs::create_dir_all(&directory).unwrap();
    let mut game = Game(
        Command::new(java)
            .current_dir(&directory)
            .args(["-Xverify:all", "-Xcheck:jni", "-cp", minecraft::CLIENT_JAR])
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/java/RunningGame.java"
            ))
            .args(LOADED)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stdout = lines(game.0.stdout.take().unwrap());
    let stderr = lines(game.0.stderr.take().unwrap());
    let before = read_until(&stdout, "running");
    assert_eq!(before, ["fed true", "hungry false", "running"]);

    inject(&game.0, &dll);
    let log = read_until(&stderr, "[liquidbounce]");
    let started = format!("started, patched {} loaded class(es)", LOADED.len());
    assert!(log.last().unwrap().contains(&started), "{log:#?}");
    assert!(
        !log.iter()
            .any(|l| l.contains("ERROR") || l.contains("error")),
        "{log:#?}"
    );

    // Handlers of loaded classes are in bridges, which the dump has too.
    for class in LOADED {
        for made in ["", "$patchit$Bridge"] {
            let path = format!(".lite-patchit/{}{made}.class", class.replace('.', "/"));
            assert!(directory.join(&path).exists(), "no {path}");
        }
    }

    // The patched classes still run.
    drop(game.0.stdin.take());
    assert_eq!(read_until(&stdout, "hungry"), ["fed true", "hungry false"]);
    assert!(game.0.wait().unwrap().success());
}
