use reelfinch_lib::app_updater::{
    apply_portable_zip_with_rollback, recover_interrupted_portable_tx,
};
use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

#[cfg(windows)]
fn wait_for_pid_exit(pid: u32, max_wait: Duration) {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return;
    }
    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        let rc = unsafe { WaitForSingleObject(handle, 200) };
        if rc == WAIT_OBJECT_0 {
            break;
        }
    }
    unsafe { CloseHandle(handle) };
}

#[cfg(not(windows))]
fn wait_for_pid_exit(_pid: u32, _max_wait: Duration) {
    thread::sleep(Duration::from_millis(500));
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if has_flag(&args, "--recover") {
        let Some(target_raw) = parse_arg(&args, "--target") else {
            eprintln!("Usage: rf_portable_updater --recover --target <portable_dir>");
            std::process::exit(2);
        };
        let target_dir = PathBuf::from(target_raw);
        match recover_interrupted_portable_tx(&target_dir) {
            Ok(Some(msg)) => {
                println!(
                    "{{\"ok\":true,\"recovered\":true,\"message\":\"{}\"}}",
                    msg.replace('"', "'")
                );
            }
            Ok(None) => {
                println!("{{\"ok\":true,\"recovered\":false}}");
            }
            Err(e) => {
                eprintln!(
                    "{{\"ok\":false,\"error\":\"{}\"}}",
                    e.message.replace('"', "'")
                );
                std::process::exit(1);
            }
        }
        return;
    }

    let Some(zip_raw) = parse_arg(&args, "--zip") else {
        eprintln!("Usage: rf_portable_updater --zip <update.zip> --target <portable_dir> [--wait-pid <pid>] [--relaunch <exe>] [--fail-after <n>]");
        std::process::exit(2);
    };
    let Some(target_raw) = parse_arg(&args, "--target") else {
        eprintln!("Missing --target <portable_dir>");
        std::process::exit(2);
    };
    let fail_after = parse_arg(&args, "--fail-after").and_then(|s| s.parse::<usize>().ok());
    let wait_pid = parse_arg(&args, "--wait-pid").and_then(|s| s.parse::<u32>().ok());
    let relaunch_exe = parse_arg(&args, "--relaunch").map(PathBuf::from);

    if let Some(pid) = wait_pid {
        wait_for_pid_exit(pid, Duration::from_secs(20));
        // Small settle gap so Windows releases executable image locks cleanly.
        thread::sleep(Duration::from_millis(250));
    }

    let zip_path = PathBuf::from(zip_raw);
    let target_dir = PathBuf::from(target_raw);

    let result = apply_portable_zip_with_rollback(&zip_path, &target_dir, fail_after);

    if let Some(exe) = relaunch_exe {
        if exe.is_file() {
            let _ = Command::new(&exe).current_dir(&target_dir).spawn();
        }
    }

    match result {
        Ok(n) => {
            println!("{{\"ok\":true,\"applied_files\":{n}}}");
        }
        Err(e) => {
            eprintln!(
                "{{\"ok\":false,\"error\":\"{}\"}}",
                e.message.replace('"', "'")
            );
            std::process::exit(1);
        }
    }
}
