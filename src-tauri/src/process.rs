use std::ffi::OsStr;
use tokio::process::{Child, Command};

/// A child process that never flashes a console window and dies with its handle.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command.kill_on_drop(true);
    command
}

/// Stops a child this app started, along with anything it started.
pub async fn stop(child: &mut Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let _ = command("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).output().await;
    }
    let _ = child.kill().await;
}
