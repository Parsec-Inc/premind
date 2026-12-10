use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use jiff::Timestamp;

use crate::constants::{APP_NAME, BLOCK_BEGIN, BLOCK_END, DAEMON_GRACE, DAEMON_POLL, PID_FILE, TICK};
use crate::store;
use crate::utils::{close_notification, config_base, current_exe, log, notify, read_if_exists, runtime_dir};

/// Roda em primeiro plano notificando os lembretes vencidos até ser parado.
pub fn run() -> Result<()> {
    let path = runtime_dir()?.join(PID_FILE);
    std::fs::create_dir_all(path.parent().context("caminho do pid inválido")?)?;
    let mut pid_file = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&path)?;
    // A trava vive enquanto o daemon vive; o kernel solta em qualquer saída.
    if !try_lock(&pid_file, libc::LOCK_EX) {
        bail!("o daemon já está rodando");
    }
    pid_file.set_len(0)?;
    write!(pid_file, "{}", std::process::id())?;
    log("daemon iniciado");
    loop {
        if let Err(err) = tick() {
            log(&format!("erro: {err:#}"));
        }
        std::thread::sleep(TICK);
    }
}

fn tick() -> Result<()> {
    let now = Timestamp::now();
    if !store::load()?.iter().any(|r| r.needs_nag(now)) {
        return Ok(());
    }
    store::update(|reminders| {
        for reminder in reminders.iter_mut().filter(|r| r.needs_nag(now)) {
            let body = format!("{}\n\nPara parar: {APP_NAME} ack {}", reminder.text, reminder.phrase);
            // Substituir no lugar não reabre o popup; fechar e mandar de novo reabre.
            close_notification(reminder.notification);
            reminder.notification = notify(&body);
            reminder.last_nag = Some(now);
            log(&format!("notificou \"{}\"", reminder.text));
        }
        Ok(())
    })
}

/// Tenta a trava sem esperar.
fn try_lock(file: &File, kind: libc::c_int) -> bool {
    unsafe { libc::flock(file.as_raw_fd(), kind | libc::LOCK_NB) == 0 }
}

/// Pid do daemon vivo, sabido pela trava que ele segura.
pub fn running() -> Option<i32> {
    let file = File::open(runtime_dir().ok()?.join(PID_FILE)).ok()?;
    if try_lock(&file, libc::LOCK_SH) {
        return None;
    }
    std::io::read_to_string(file).ok()?.trim().parse().ok()
}

/// Espera até o daemon estar no estado pedido.
fn wait_until(alive: bool) -> Result<()> {
    let started = Instant::now();
    while running().is_some() != alive {
        if started.elapsed() > DAEMON_GRACE {
            bail!(if alive { "o daemon não subiu; veja o log" } else { "o daemon não saiu a tempo" });
        }
        std::thread::sleep(DAEMON_POLL);
    }
    Ok(())
}

/// Inicia o daemon fora da sessão do terminal.
pub fn start() -> Result<()> {
    if running().is_some() {
        return Ok(());
    }
    let status = Command::new("setsid")
        .arg("-f")
        .arg(current_exe()?)
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("falha ao iniciar o daemon")?;
    if !status.success() {
        bail!("setsid falhou ao iniciar o daemon");
    }
    wait_until(true)
}

/// Para o daemon com SIGTERM; `false` se ele já estava parado.
pub fn stop() -> Result<bool> {
    let Some(pid) = running() else { return Ok(false) };
    if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        bail!("falha ao parar o daemon (pid {pid})");
    }
    wait_until(false)?;
    log("daemon parado");
    Ok(true)
}

/// Arquivo de autostart conforme o desktop.
enum Target {
    HyprLua(PathBuf),
    HyprConf(PathBuf),
    Desktop(PathBuf),
}

impl Target {
    fn file(&self) -> &Path {
        match self {
            Target::HyprLua(file) | Target::HyprConf(file) | Target::Desktop(file) => file,
        }
    }

    fn comment(&self) -> &'static str {
        match self {
            Target::HyprLua(_) => "--",
            Target::HyprConf(_) | Target::Desktop(_) => "#",
        }
    }

    fn body(&self, command: &str) -> String {
        match self {
            Target::HyprLua(_) => format!("hl.on(\"hyprland.start\", function()\n    hl.exec_cmd({command:?})\nend)"),
            Target::HyprConf(_) => format!("exec-once = {command}"),
            Target::Desktop(_) => format!("[Desktop Entry]\nType=Application\nName={APP_NAME}\nExec={command}"),
        }
    }
}

/// Hyprland Lua, Hyprland `.conf` ou autostart XDG nos demais desktops.
fn autostart_target() -> Result<Target> {
    let hypr = config_base()?.join("hypr");
    if hypr.join("hyprland.lua").exists() {
        let custom = hypr.join("custom");
        return Ok(Target::HyprLua(if custom.is_dir() { custom.join("execs.lua") } else { hypr.join("hyprland.lua") }));
    }
    if hypr.join("hyprland.conf").exists() {
        return Ok(Target::HyprConf(hypr.join("hyprland.conf")));
    }
    Ok(Target::Desktop(config_base()?.join("autostart").join(format!("{APP_NAME}.desktop"))))
}

/// Registra o daemon no autostart; devolve o arquivo alterado.
pub fn install() -> Result<PathBuf> {
    let target = autostart_target()?;
    let comment = target.comment();
    let current = read_if_exists(target.file())?.unwrap_or_default();
    let mut updated = strip_block(&current, comment).trim_end().to_string();
    if !updated.is_empty() {
        updated.push_str("\n\n");
    }
    let body = target.body(&format!("{} daemon", current_exe()?.display()));
    updated.push_str(&format!("{comment} {BLOCK_BEGIN}\n{body}\n{comment} {BLOCK_END}\n"));
    write_with_backup(target.file(), &current, &updated)?;
    Ok(target.file().to_path_buf())
}

/// Remove o bloco do autostart; `None` se não havia.
pub fn uninstall() -> Result<Option<PathBuf>> {
    let target = autostart_target()?;
    let current = read_if_exists(target.file())?.unwrap_or_default();
    let updated = strip_block(&current, target.comment());
    if updated == current {
        return Ok(None);
    }
    write_with_backup(target.file(), &current, &updated)?;
    Ok(Some(target.file().to_path_buf()))
}

/// Grava no lugar, preservando symlinks, e guarda a versão anterior em `.premind.bak`.
fn write_with_backup(path: &Path, previous: &str, updated: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !previous.is_empty() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".premind.bak");
        std::fs::write(&backup, previous)?;
    }
    std::fs::write(path, updated).with_context(|| format!("falha ao gravar {}", path.display()))
}

/// Tira o bloco delimitado do premind.
fn strip_block(content: &str, comment: &str) -> String {
    let begin = format!("{comment} {BLOCK_BEGIN}");
    let end = format!("{comment} {BLOCK_END}");
    let (Some(start), Some(stop)) = (content.find(&begin), content.find(&end)) else {
        return content.to_string();
    };
    let before = content[..start].trim_end_matches('\n');
    let after = content[stop + end.len()..].trim_start_matches('\n');
    match (before.is_empty(), after.is_empty()) {
        (true, _) => after.to_string(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n\n{after}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_only_our_block() {
        let content = "a\n\n-- >>> premind >>>\nx\n-- <<< premind <<<\n\nb\n";
        assert_eq!(strip_block(content, "--"), "a\n\nb\n");
        assert_eq!(strip_block("a\n", "--"), "a\n");
    }
}
