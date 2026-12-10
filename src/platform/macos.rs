use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result};

use crate::constants::{APP_NAME, LAUNCH_AGENT, MAC_SOUND, NOTIFY_TITLE};
use crate::utils::{current_exe, home, spawn_quiet};

/// Onde ficam os lembretes e o log.
pub fn state_dir() -> Result<PathBuf> {
    Ok(home()?.join("Library/Application Support").join(APP_NAME))
}

/// Onde fica o pid do daemon.
pub fn runtime_dir() -> Result<PathBuf> {
    state_dir()
}

/// Mostra notificação com som na Central de Notificações; o macOS não devolve id.
pub fn notify(body: &str) -> Option<u32> {
    // Texto por argv, sem escapar AppleScript.
    spawn_quiet(Command::new("osascript").args([
        "-e",
        "on run argv",
        "-e",
        &format!("display notification (item 1 of argv) with title (item 2 of argv) sound name \"{MAC_SOUND}\""),
        "-e",
        "end run",
        body,
        NOTIFY_TITLE,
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
