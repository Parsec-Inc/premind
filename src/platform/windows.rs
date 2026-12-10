use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::constants::{APP_NAME, POWERSHELL_APP_ID, WINDOWS_RUN_KEY};
use premind::manifest::with_suffix;

use crate::utils::{current_exe, spawn_quiet};

/// Processo sem janela de console.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Processo fora do console de quem o iniciou.
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Prepara os tipos WinRT de toast no PowerShell.
const TOAST_SETUP: &str = "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null;";

/// Onde ficam os lembretes e o log.
pub fn state_dir() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("variável LOCALAPPDATA não definida")?;
    Ok(PathBuf::from(base).join(APP_NAME))
}

/// Onde fica o pid do daemon.
pub fn runtime_dir() -> Result<PathBuf> {
    state_dir()
}

/// PowerShell sem janela.
pub fn hidden_powershell() -> Command {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive"]).creation_flags(CREATE_NO_WINDOW);
    command
}

/// PowerShell de toast, com o texto passado por variáveis de ambiente.
fn powershell(script: &str) -> Command {
    let mut command = hidden_powershell();
    command.args(["-Command", script]).env("PREMIND_APP", POWERSHELL_APP_ID).env("PREMIND_GROUP", APP_NAME);
    command
}

/// Mostra um toast; o urgente é de lembrete, fica na tela e toca som. Devolve a tag dele.
pub fn notify(title: &str, body: &str, urgent: bool) -> Option<u32> {
    let tag = jiff::Timestamp::now().subsec_nanosecond().unsigned_abs();
    let (scenario, actions) = if urgent {
        (" scenario='reminder'", "<actions><action activationType='system' arguments='dismiss' content=''/></actions>")
    } else {
        ("", "")
    };
    let script = format!(
        "{TOAST_SETUP} $e = [Security.SecurityElement]; $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $xml.LoadXml(\"<toast{scenario}><visual><binding template='ToastGeneric'><text>$($e::Escape($env:PREMIND_TITLE))</text><text>$($e::Escape($env:PREMIND_BODY))</text></binding></visual>{actions}</toast>\"); \
         $t = New-Object Windows.UI.Notifications.ToastNotification $xml; $t.Tag = $env:PREMIND_TAG; $t.Group = $env:PREMIND_GROUP; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($env:PREMIND_APP).Show($t)"
    );
    let mut command = powershell(&script);
    command.env("PREMIND_TITLE", title).env("PREMIND_BODY", body).env("PREMIND_TAG", tag.to_string());
    spawn_quiet(&mut command).then_some(tag)
}

/// Tira o toast da tela e da central, sem esperar nem falhar.
pub fn close_notification(id: Option<u32>) {
    let Some(tag) = id else { return };
    let script = format!(
        "{TOAST_SETUP} [Windows.UI.Notifications.ToastNotificationManager]::History.Remove($env:PREMIND_TAG, $env:PREMIND_GROUP, $env:PREMIND_APP)"
    );
    spawn_quiet(powershell(&script).env("PREMIND_TAG", tag.to_string()));
}

/// Inicia o daemon sem console, fora do terminal.
pub fn spawn_daemon(exe: &Path) -> Result<()> {
    Command::new(exe)
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .context("falha ao iniciar o daemon")?;
    Ok(())
}

/// Encerra o processo.
pub fn terminate(pid: u32) -> Result<()> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("falha ao rodar taskkill")?;
    if !status.success() {
        bail!("falha ao parar o daemon (pid {pid})");
    }
    Ok(())
}

/// Troca com privilégio pelo UAC: um .cmd na pasta temporária, aberto pelo PowerShell.
pub fn elevated_swap(binary: &Path, exe: &Path, staging: &Path) -> std::io::Result<Command> {
    let script = staging.join("swap.cmd");
    std::fs::write(&script, swap_script(binary, exe))?;
    let mut command = hidden_powershell();
    command
        .arg("-Command")
        .arg("$p = Start-Process -FilePath $env:PREMIND_SWAP -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode")
        .env("PREMIND_SWAP", &script);
    Ok(command)
}

/// Passos .cmd que tiram o exe rodando do caminho e copiam o novo.
fn swap_script(binary: &Path, exe: &Path) -> String {
    let quote = |p: &Path| format!("\"{}\"", p.display().to_string().replace('%', "%%"));
    let old = quote(&with_suffix(exe, ".old"));
    let (binary, exe) = (quote(binary), quote(exe));
    format!("@echo off\r\ndel /f /q {old} 2>nul\r\nmove /y {exe} {old} >nul || exit /b 1\r\ncopy /y {binary} {exe} >nul || (move /y {old} {exe} >nul & exit /b 1)\r\n")
}

fn reg(args: &[&str]) -> Result<bool> {
    let status = Command::new("reg")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("falha ao rodar reg")?;
    Ok(status.success())
}

/// Registra o daemon para iniciar no login; devolve a chave usada.
pub fn install() -> Result<PathBuf> {
    let command = format!("\"{}\" daemon", current_exe()?.display());
    if !reg(&["add", WINDOWS_RUN_KEY, "/v", APP_NAME, "/t", "REG_SZ", "/d", &command, "/f"])? {
        bail!("falha ao gravar {WINDOWS_RUN_KEY}");
    }
    Ok(PathBuf::from(format!(r"{WINDOWS_RUN_KEY}\{APP_NAME}")))
}

/// Tira o daemon do login; `None` se não estava.
pub fn uninstall() -> Result<Option<PathBuf>> {
    let removed = reg(&["delete", WINDOWS_RUN_KEY, "/v", APP_NAME, "/f"])?;
    Ok(removed.then(|| PathBuf::from(format!(r"{WINDOWS_RUN_KEY}\{APP_NAME}"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_keeps_old_exe_on_copy_failure() {
        let script = swap_script(Path::new(r"C:\t\premind"), Path::new(r"C:\P\premind.exe"));
        assert!(script.contains(r#"move /y "C:\P\premind.exe" "C:\P\premind.exe.old""#));
        assert!(script.contains(r#"(move /y "C:\P\premind.exe.old" "C:\P\premind.exe" >nul & exit /b 1)"#));
    }
}
