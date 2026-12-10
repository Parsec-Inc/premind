use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::constants::{APP_NAME, NOTIFY_TITLE, POWERSHELL_APP_ID, WINDOWS_RUN_KEY};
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

/// PowerShell sem janela, com o texto passado por variáveis de ambiente.
fn powershell(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]).creation_flags(CREATE_NO_WINDOW);
    command.env("PREMIND_APP", POWERSHELL_APP_ID).env("PREMIND_GROUP", APP_NAME);
    command
}

/// Mostra um toast de lembrete, que fica na tela e toca som; devolve a tag dele.
pub fn notify(body: &str) -> Option<u32> {
    let tag = jiff::Timestamp::now().subsec_nanosecond().unsigned_abs();
    let script = format!(
        "{TOAST_SETUP} $e = [Security.SecurityElement]; $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $xml.LoadXml(\"<toast scenario='reminder'><visual><binding template='ToastGeneric'><text>$($e::Escape($env:PREMIND_TITLE))</text><text>$($e::Escape($env:PREMIND_BODY))</text></binding></visual><actions><action activationType='system' arguments='dismiss' content=''/></actions></toast>\"); \
         $t = New-Object Windows.UI.Notifications.ToastNotification $xml; $t.Tag = $env:PREMIND_TAG; $t.Group = $env:PREMIND_GROUP; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($env:PREMIND_APP).Show($t)"
    );
    let mut command = powershell(&script);
    command.env("PREMIND_TITLE", NOTIFY_TITLE).env("PREMIND_BODY", body).env("PREMIND_TAG", tag.to_string());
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
