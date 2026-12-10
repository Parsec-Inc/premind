use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::env::consts::{EXE_SUFFIX, OS};
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result, anyhow, bail};
use premind::manifest::{Manifest, sidecar, with_suffix};
use serde::Deserialize;

use crate::constants::{APP_NAME, GITHUB_ACCEPT, GITHUB_LATEST_URL, MAX_UPDATE_BYTES, UPDATE_STAGING, UPDATE_TIMEOUT, UPDATE_USER_AGENT};
use crate::daemon;
use crate::platform::elevated_swap;
use crate::utils::current_exe;

/// É build de release, publicada pela esteira?
pub fn release_build() -> bool {
    option_env!("PREMIND_DIST") == Some("1")
}

/// Esta build participa das atualizações?
pub fn enabled() -> bool {
    release_build() && !pubkey().is_empty()
}

fn pubkey() -> &'static str {
    include_str!("../release-pubkey.txt").trim()
}

/// Versão desta build.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Nome do binário publicado para este sistema.
fn dist_name() -> String {
    format!("{APP_NAME}-{OS}{EXE_SUFFIX}")
}

/// Versão nova e assinada publicada no GitHub.
#[derive(Clone)]
pub struct Offer {
    manifest: Manifest,
    binary_url: String,
}

impl Offer {
    /// Versão oferecida.
    pub fn version(&self) -> &str {
        &self.manifest.version
    }
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Baixa com o curl do sistema.
fn download(url: &str) -> Result<Vec<u8>> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", &UPDATE_TIMEOUT.as_secs().to_string(), "--max-filesize", &MAX_UPDATE_BYTES.to_string()])
        .args(["-H", GITHUB_ACCEPT, "-A", UPDATE_USER_AGENT, url])
        .output()
        .context("não consegui rodar o curl")?;
    if !output.status.success() {
        bail!("download falhou: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

/// Versão como tupla comparável; o que não for número conta como zero.
fn parse_version(text: &str) -> (u64, u64, u64) {
    let mut parts = text.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

/// A release mais recente, se tiver build assinada mais nova para este sistema.
pub fn check() -> Result<Option<Offer>> {
    let release: GithubRelease = serde_json::from_slice(&download(GITHUB_LATEST_URL)?).context("resposta inesperada do GitHub")?;
    if parse_version(&release.tag_name) <= parse_version(current()) {
        return Ok(None);
    }
    let name = dist_name();
    let url = |wanted: &Path| release.assets.iter().find(|a| Path::new(&a.name) == wanted).map(|a| a.browser_download_url.clone());
    let (Some(binary_url), Some(sig_url)) = (url(Path::new(&name)), url(&sidecar(Path::new(&name)))) else {
        bail!("a versão {:?} ainda não tem build assinada para este sistema", release.tag_name);
    };
    let manifest: Manifest = serde_json::from_slice(&download(&sig_url)?).context("assinatura malformada no GitHub")?;
    if manifest.platform != OS || manifest.version != release.tag_name || manifest.size > MAX_UPDATE_BYTES {
        bail!("a assinatura da versão {:?} não confere com a release", release.tag_name);
    }
    // A versão só é mostrada depois de assinada, nunca direto do GitHub.
    manifest.authentic(pubkey()).map_err(|e| anyhow!(e))?;
    Ok(Some(Offer { manifest, binary_url }))
}

/// Baixa, confere a assinatura, troca o executável e reinicia o daemon que estiver rodando.
pub fn install(offer: &Offer) -> Result<()> {
    let bytes = download(&offer.binary_url)?;
    offer.manifest.verify(pubkey(), &bytes).map_err(|e| anyhow!(e))?;
    let exe = &real_exe()?;
    match install_direct(exe, &bytes) {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => install_elevated(exe, &bytes, &offer.manifest.sha256)?,
        result => result.with_context(|| format!("não consegui trocar o executável em {}", exe.display()))?,
    }
    if daemon::stop()? {
        daemon::start()?;
    }
    Ok(())
}

/// Arquivo de verdade por trás do executável, sem links.
fn real_exe() -> Result<PathBuf> {
    let exe = current_exe()?;
    // No Windows o caminho canônico ganharia o prefixo \\?\.
    Ok(if cfg!(unix) { fs::canonicalize(exe)? } else { exe })
}

/// Troca o executável por um arquivo novo ao lado.
fn install_direct(exe: &Path, bytes: &[u8]) -> io::Result<()> {
    let fresh = with_suffix(exe, ".new");
    fs::write(&fresh, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755))?;
    }
    if cfg!(unix) {
        return fs::rename(&fresh, exe);
    }
    // O Windows não sobrescreve programa rodando, mas deixa renomear; se a troca falhar, o antigo volta.
    let old = with_suffix(exe, ".old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old)?;
    fs::rename(&fresh, exe).inspect_err(|_| {
        let _ = fs::rename(&old, exe);
    })
}

/// Prepara a build numa pasta temporária e deixa um ajudante com privilégio colocá-la no lugar.
fn install_elevated(exe: &Path, bytes: &[u8], sha256: &str) -> Result<()> {
    let staging = std::env::temp_dir().join(format!("{UPDATE_STAGING}-{}", std::process::id()));
    let status = (|| -> Result<ExitStatus> {
        fs::create_dir_all(&staging)?;
        let binary = staging.join(APP_NAME);
        fs::write(&binary, bytes)?;
        elevated_swap(&binary, exe, sha256).status().context("não consegui pedir a senha de administrador")
    })();
    let _ = fs::remove_dir_all(&staging);
    if !status.context("não consegui preparar a atualização")?.success() {
        bail!("a troca do executável em {} não foi autorizada", exe.display());
    }
    Ok(())
}

/// Apaga o que uma atualização anterior deixou para trás.
pub fn cleanup() {
    if let Ok(exe) = real_exe() {
        let _ = fs::remove_file(with_suffix(&exe, ".old"));
        let _ = fs::remove_file(with_suffix(&exe, ".new"));
    }
}

/// Reabre o executável novo com os mesmos argumentos; não volta.
pub fn restart() -> ! {
    let Ok(exe) = current_exe() else {
        eprintln!("Atualizado. Abra a premind de novo.");
        std::process::exit(0);
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(exe).args(&args).exec();
        eprintln!("Atualizado, mas não consegui reabrir a premind ({err}). Abra de novo.");
        std::process::exit(1);
    }
    #[cfg(not(unix))]
    {
        let code = Command::new(exe).args(&args).status().ok().and_then(|s| s.code()).unwrap_or(0);
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert!(parse_version("v1.0.0") > parse_version("0.99.0"));
        assert_eq!(parse_version("0.2.0"), (0, 2, 0));
    }

}
