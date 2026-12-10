use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use jiff::Timestamp;

use crate::constants::{APP_NAME, AUTOSTART_FILE, DAEMON_GRACE, DAEMON_LOCK_FILE, DAEMON_POLL, NOTIFY_TITLE, PID_FILE, TICK, UPDATE_CHECK_EVERY, UPDATE_NOTIFIED_FILE};
use crate::platform::{self, close_notification, notify, runtime_dir, spawn_daemon, state_dir, terminate};
use crate::store;
use crate::update;
use crate::utils::{current_exe, log, read_if_exists, write_atomic};

/// Roda em primeiro plano notificando os lembretes vencidos até ser parado.
pub fn run() -> Result<()> {
    let dir = runtime_dir()?;
    std::fs::create_dir_all(&dir)?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(DAEMON_LOCK_FILE))?;
    // A trava vive enquanto o daemon vive; o sistema solta em qualquer saída.
    if let Err(err) = lock.try_lock() {
        match err {
            TryLockError::WouldBlock => bail!("o daemon já está rodando"),
            TryLockError::Error(err) => return Err(err).context("falha ao travar o daemon"),
        }
    }
    write_atomic(&dir.join(PID_FILE), std::process::id().to_string().as_bytes())?;
    log("daemon iniciado");
    if update::enabled() {
        std::thread::spawn(|| {
            loop {
                if let Err(err) = announce_update() {
                    log(&format!("busca de atualização: {err:#}"));
                }
                std::thread::sleep(UPDATE_CHECK_EVERY);
            }
        });
    }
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
            reminder.notification = notify(NOTIFY_TITLE, &body, true);
            reminder.last_nag = Some(now);
            log(&format!("notificou \"{}\"", reminder.text));
        }
        Ok(())
    })
}

/// Registra o autostart na primeira vez e sobe o daemon parado.
pub fn ensure() {
    // Build de desenvolvimento não registra o próprio caminho no login.
    if update::release_build()
        && let Ok(marker) = autostart_marker()
        && !marker.exists()
    {
        match install() {
            Ok(file) => eprintln!("autostart registrado em {}", file.display()),
            Err(err) => eprintln!("aviso: não consegui registrar o autostart: {err:#}"),
        }
    }
    if running().is_none()
        && let Err(err) = current_exe().and_then(|exe| spawn_daemon(&exe))
    {
        eprintln!("aviso: não consegui iniciar o daemon, nada será notificado: {err:#}");
    }
}

/// Marcador de que o autostart automático já foi resolvido, registrado ou recusado.
fn autostart_marker() -> Result<PathBuf> {
    Ok(state_dir()?.join(AUTOSTART_FILE))
}

/// Registra o autostart.
pub fn install() -> Result<PathBuf> {
    let file = platform::install()?;
    write_atomic(&autostart_marker()?, b"")?;
    Ok(file)
}

/// Tira o autostart sem que ele volte sozinho.
pub fn uninstall() -> Result<Option<PathBuf>> {
    write_atomic(&autostart_marker()?, b"")?;
    platform::uninstall()
}

/// Avisa uma vez por versão nova publicada.
fn announce_update() -> Result<()> {
    let Some(offer) = update::check()? else { return Ok(()) };
    let marker = state_dir()?.join(UPDATE_NOTIFIED_FILE);
    if read_if_exists(&marker)?.as_deref() == Some(offer.version()) {
        return Ok(());
    }
    notify(&format!("premind {} disponível", offer.version()), &format!("Rode `{APP_NAME} update` ou aperte U na TUI."), false);
    log(&format!("avisou a versão {}", offer.version()));
    write_atomic(&marker, offer.version().as_bytes())
}

/// Pid do daemon vivo, sabido pela trava que ele segura.
pub fn running() -> Option<u32> {
    let dir = runtime_dir().ok()?;
    let lock = File::open(dir.join(DAEMON_LOCK_FILE)).ok()?;
    if lock.try_lock_shared().is_ok() {
        return None;
    }
    std::fs::read_to_string(dir.join(PID_FILE)).ok()?.trim().parse().ok()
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
    spawn_daemon(&current_exe()?)?;
    wait_until(true)
}

/// Para o daemon com SIGTERM; `false` se ele já estava parado.
pub fn stop() -> Result<bool> {
    let Some(pid) = running() else { return Ok(false) };
    terminate(pid)?;
    wait_until(false)?;
    log("daemon parado");
    Ok(true)
}
