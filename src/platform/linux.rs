use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use premind::manifest::with_suffix;

use crate::constants::{APP_NAME, BLOCK_BEGIN, BLOCK_END, ELEVATED_SWAP, NOTIFY_SOUND, SOUND_DIR, UPDATE_STAGING};
use crate::utils::{current_exe, home, read_if_exists, spawn_quiet};

/// Diretório XDG base, com fallback relativo ao home.
fn xdg_base(var: &str, fallback: &str) -> Result<PathBuf> {
    match std::env::var_os(var) {
        Some(dir) if !dir.is_empty() => Ok(PathBuf::from(dir)),
        _ => Ok(home()?.join(fallback)),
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

/// Mostra notificação; a urgente é crítica e toca som. Devolve o id dela.
pub fn notify(title: &str, body: &str, urgent: bool) -> Option<u32> {
    if urgent {
        // O som sai daqui porque nem todo servidor de notificação toca o próprio.
        play_sound();
    }
    let urgency = if urgent { "critical" } else { "normal" };
    let output = Command::new("notify-send")
        .args(["--app-name", APP_NAME, "--urgency", urgency, "--print-id", title, body])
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

    fn body(&self, exe: &str) -> String {
        // Hyprland passa o comando ao shell; o .desktop tem aspas próprias.
        let shell = format!("'{}' daemon", exe.replace('\'', r"'\''"));
        match self {
            Target::HyprLua(_) => format!("hl.on(\"hyprland.start\", function()\n    hl.exec_cmd({shell:?})\nend)"),
            Target::HyprConf(_) => format!("exec-once = {shell}"),
            Target::Desktop(_) => {
                // Escapa para o argumento entre aspas e de novo para o valor do arquivo, como pede a especificação.
                let quoted = exe.replace('\\', r"\\\\").replace('"', r#"\\""#).replace('`', r"\\`").replace('$', r"\\$").replace('%', "%%");
                format!("[Desktop Entry]\nType=Application\nName={APP_NAME}\nExec=\"{quoted}\" daemon")
            }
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
    let exe = current_exe()?.display().to_string();
    if exe.contains(['\n', '\r']) {
        bail!("o caminho do executável tem quebra de linha: {exe:?}");
    }
    let body = target.body(&exe);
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
        std::fs::write(with_suffix(path, ".premind.bak"), previous)?;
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

/// Troca com privilégio pelo polkit, que mostra o pedido de senha do sistema.
pub fn elevated_swap(binary: &Path, exe: &Path, sha256: &str) -> Command {
    let mut command = Command::new("pkexec");
    command.args(["/bin/sh", "-c", ELEVATED_SWAP, UPDATE_STAGING]).args([binary, exe]).arg(sha256);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_exe_for_each_target() {
        let exe = r#"/opt/my apps/it's "pm"/premind"#;
        let conf = Target::HyprConf(PathBuf::new()).body(exe);
        assert_eq!(conf, r#"exec-once = '/opt/my apps/it'\''s "pm"/premind' daemon"#);
        let desktop = Target::Desktop(PathBuf::new()).body(exe);
        assert!(desktop.ends_with(r#"Exec="/opt/my apps/it's \\"pm\\"/premind" daemon"#), "{desktop}");
    }

    #[test]
    fn strips_only_our_block() {
        let content = "a\n\n-- >>> premind >>>\nx\n-- <<< premind <<<\n\nb\n";
        assert_eq!(strip_block(content, "--"), "a\n\nb\n");
        assert_eq!(strip_block("a\n", "--"), "a\n");
    }
}
