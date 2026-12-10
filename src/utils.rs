use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::constants::LOG_FILE;
use crate::platform::state_dir;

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

/// Roda `work` numa thread; o resultado chega pelo canal.
pub fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> std::sync::mpsc::Receiver<T> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

/// Lê o arquivo como texto; ausente vira `None`.
pub fn read_if_exists(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("falha ao ler {}", path.display())),
    }
}

/// Diretório home do usuário.
#[cfg(unix)]
pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).context("variável HOME não definida")
}

/// Caminho real do próprio executável, guardado na primeira chamada.
pub fn current_exe() -> Result<PathBuf> {
    static EXE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    // No Unix resolve links, como o do Homebrew; no Windows o caminho canônico ganharia o prefixo \\?\.
    EXE.get_or_init(|| std::env::current_exe().and_then(|exe| if cfg!(unix) { std::fs::canonicalize(exe) } else { Ok(exe) }).ok())
        .clone()
        .context("não foi possível achar o próprio executável")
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

/// Roda o comando sem esperar, recolhendo o processo numa thread; devolve se ele iniciou.
pub fn spawn_quiet(command: &mut Command) -> bool {
    let Ok(mut child) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return false;
    };
    std::thread::spawn(move || child.wait());
    true
}
