#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    if juling_tip::serve(env!("CARGO_PKG_VERSION")).is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
