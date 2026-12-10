use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::constants::{APP_NAME, LOG_FILE, NOTIFY_SOUND, NOTIFY_TITLE, SOUND_DIR};

/// Diretório XDG base, com fallback relativo ao home.
fn xdg_base(var: &str, fallback: &str) -> Result<PathBuf> {
    match std::env::var_os(var) {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir)),
        _ => Ok(PathBuf::from(std::env::var_os("HOME").context("variável HOME não definida")?).join(fallback)),
    }
}

/// Onde ficam os lembretes e o log.
pub fn state_dir() -> Result<PathBuf> {
    Ok(xdg_base("XDG_STATE_HOME", ".local/state")?.join(APP_NAME))
}

/// Onde fica o pid do daemon.
pub fn runtime_dir() -> Result<PathBuf> {
    Ok(xdg_base("XDG_RUNTIME_DIR", ".local/state")?.join(APP_NAME))
}

/// Diretório de configuração do usuário.
pub fn config_base() -> Result<PathBuf> {
    xdg_base("XDG_CONFIG_HOME", ".config")
}

/// Grava por arquivo temporário e rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// Lê o arquivo como texto; ausente vira `None`.
pub fn read_if_exists(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("falha ao ler {}", path.display())),
    }
}

/// Caminho do próprio executável.
pub fn current_exe() -> Result<PathBuf> {
    std::env::current_exe().context("não foi possível achar o próprio executável")
}

/// Acrescenta uma linha com data e hora ao log, ignorando falhas.
pub fn log(message: &str) {
    let Ok(dir) = state_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.join(LOG_FILE)) else {
        return;
    };
    let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S");
    let _ = writeln!(file, "[{now}] {message}");
}

/// Mostra notificação crítica com som; devolve o id dela.
pub fn notify(body: &str) -> Option<u32> {
    // O som sai daqui porque nem todo servidor de notificação toca o próprio.
    play_sound();
    let output = Command::new("notify-send")
        .args(["--app-name", APP_NAME, "--urgency", "critical", "--print-id", NOTIFY_TITLE, body])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

/// Fecha a notificação na área de trabalho, sem esperar nem falhar.
pub fn close_notification(id: Option<u32>) {
    let Some(id) = id else { return };
    spawn_quiet(
        Command::new("gdbus")
            .args(["call", "--session", "--dest", "org.freedesktop.Notifications"])
            .args(["--object-path", "/org/freedesktop/Notifications"])
            .args(["--method", "org.freedesktop.Notifications.CloseNotification", &id.to_string()]),
    );
}

/// Toca o som do aviso com o primeiro tocador instalado.
fn play_sound() {
    let file = format!("{SOUND_DIR}/{NOTIFY_SOUND}.oga");
    let mut players = [Command::new("canberra-gtk-play"), Command::new("pw-play"), Command::new("paplay")];
    players[0].args(["--id", NOTIFY_SOUND, "--description", APP_NAME]);
    players[1].arg(&file);
    players[2].arg(&file);
    let _ = players.iter_mut().any(spawn_quiet);
}

/// Roda o comando sem esperar, recolhendo o processo numa thread; devolve se ele iniciou.
fn spawn_quiet(command: &mut Command) -> bool {
    let Ok(mut child) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    std::thread::spawn(move || child.wait());
    true
}
