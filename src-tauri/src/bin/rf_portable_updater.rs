use reelfinch_lib::app_updater::apply_portable_zip_with_rollback;
use std::env;
use std::path::PathBuf;

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let Some(zip_raw) = parse_arg(&args, "--zip") else {
        eprintln!("Usage: rf_portable_updater --zip <update.zip> --target <portable_dir> [--fail-after <n>]");
        std::process::exit(2);
    };
    let Some(target_raw) = parse_arg(&args, "--target") else {
        eprintln!("Missing --target <portable_dir>");
        std::process::exit(2);
    };
    let fail_after = parse_arg(&args, "--fail-after").and_then(|s| s.parse::<usize>().ok());

    let zip_path = PathBuf::from(zip_raw);
    let target_dir = PathBuf::from(target_raw);

    match apply_portable_zip_with_rollback(&zip_path, &target_dir, fail_after) {
        Ok(n) => {
            println!("{{\"ok\":true,\"applied_files\":{n}}}");
        }
        Err(e) => {
            eprintln!("{{\"ok\":false,\"error\":\"{}\"}}", e.message.replace('"', "'"));
            std::process::exit(1);
        }
    }
}
