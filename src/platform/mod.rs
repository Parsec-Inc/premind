#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
pub use unix::*;

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::process::{Command, Stdio};

    use anyhow::{Context, Result, bail};

    /// Inicia o daemon numa sessão própria, fora do terminal.
    pub fn spawn_daemon(exe: &Path) -> Result<()> {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new(exe);
        command.arg("daemon").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // SAFETY: setsid é seguro entre fork e exec.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        command.spawn().context("falha ao iniciar o daemon")?;
        Ok(())
    }

    /// Pede para o processo sair.
    pub fn terminate(pid: u32) -> Result<()> {
        if unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) } != 0 {
            bail!("falha ao parar o daemon (pid {pid})");
        }
        Ok(())
    }
}
