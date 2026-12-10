use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use crate::constants::{APP_NAME, ELEVATED_SWAP, LAUNCH_AGENT, MAC_SOUND, UPDATE_STAGING};
use crate::utils::{current_exe, home, spawn_quiet};

/// Onde ficam os lembretes e o log.
pub fn state_dir() -> Result<PathBuf> {
    Ok(home()?.join("Library/Application Support").join(APP_NAME))
}

/// Onde fica o pid do daemon.
pub fn runtime_dir() -> Result<PathBuf> {
    state_dir()
}

/// Mostra notificação na Central de Notificações, com som se urgente; o macOS não devolve id.
pub fn notify(title: &str, body: &str, urgent: bool) -> Option<u32> {
    let sound = if urgent { format!(" sound name \"{MAC_SOUND}\"") } else { String::new() };
    // Texto por argv, sem escapar AppleScript.
    spawn_quiet(Command::new("osascript").args([
        "-e",
        "on run argv",
        "-e",
        &format!("display notification (item 1 of argv) with title (item 2 of argv){sound}"),
        "-e",
        "end run",
        body,
        title,
    ]));
    None
}

/// O osascript não fecha notificações; nada a fazer.
pub fn close_notification(_id: Option<u32>) {}

fn agent_file() -> Result<PathBuf> {
    Ok(home()?.join("Library/LaunchAgents").join(format!("{LAUNCH_AGENT}.plist")))
}

/// Registra o daemon como LaunchAgent; devolve o arquivo criado.
pub fn install() -> Result<PathBuf> {
    let file = agent_file()?;
    let exe = current_exe()?.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>{LAUNCH_AGENT}</string>
    <key>ProgramArguments</key><array><string>{exe}</string><string>daemon</string></array>
    <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
    );
    std::fs::create_dir_all(file.parent().context("caminho do LaunchAgent inválido")?)?;
    std::fs::write(&file, plist).with_context(|| format!("falha ao gravar {}", file.display()))?;
    Ok(file)
}

/// Remove o LaunchAgent; `None` se não havia.
pub fn uninstall() -> Result<Option<PathBuf>> {
    let file = agent_file()?;
    if !file.exists() {
        return Ok(None);
    }
    std::fs::remove_file(&file).with_context(|| format!("falha ao apagar {}", file.display()))?;
    Ok(Some(file))
}

/// Troca com privilégio pelo pedido de senha de administrador do AppleScript.
pub fn elevated_swap(binary: &Path, exe: &Path, sha256: &str) -> Command {
    let script = [
        "on run argv",
        r#"do shell script "/bin/sh -c " & quoted form of (system attribute "PREMIND_SWAP") & " " & (system attribute "PREMIND_ARGV0") & " " & quoted form of (item 1 of argv) & " " & quoted form of (item 2 of argv) & " " & quoted form of (item 3 of argv) with administrator privileges"#,
        "end run",
    ];
    let mut command = Command::new("osascript");
    for line in script {
        command.args(["-e", line]);
    }
    command.args([binary, exe]).arg(sha256).env("PREMIND_SWAP", ELEVATED_SWAP).env("PREMIND_ARGV0", UPDATE_STAGING);
    command
}
