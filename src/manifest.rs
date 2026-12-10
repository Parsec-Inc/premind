use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Descrição assinada de uma build, publicada num `.sig` ao lado do binário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub platform: String,
    pub version: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// Bytes em hexadecimal minúsculo.
pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Manifest {
    fn message(platform: &str, version: &str, size: u64, sha256: &str) -> String {
        format!("premind-release:{platform}:{version}:{size}:{sha256}")
    }

    /// Assina a build `bytes` dessa plataforma e versão.
    pub fn sign(key: &SigningKey, platform: &str, version: &str, bytes: &[u8]) -> Manifest {
        let (size, sha256) = (bytes.len() as u64, sha256_hex(bytes));
        let signature = key.sign(Self::message(platform, version, size, &sha256).as_bytes());
        Manifest { platform: platform.into(), version: version.into(), size, sha256, signature: format!("{signature:x}") }
    }

    /// Confere que a chave `pubkey_hex` assinou esta descrição.
    pub fn authentic(&self, pubkey_hex: &str) -> Result<(), String> {
        let key: [u8; 32] = hex_decode(pubkey_hex).and_then(|k| k.try_into().ok()).ok_or("chave pública de atualização inválida")?;
        let key = VerifyingKey::from_bytes(&key).map_err(|_| "chave pública de atualização inválida")?;
        let signature: Signature = self.signature.parse().map_err(|_| "assinatura malformada")?;
        key.verify_strict(Self::message(&self.platform, &self.version, self.size, &self.sha256).as_bytes(), &signature)
            .map_err(|_| "assinatura inválida: essa build não foi publicada pelo dono da premind".into())
    }

    /// Confere que `bytes` são a build descrita e que a chave `pubkey_hex` assinou.
    pub fn verify(&self, pubkey_hex: &str, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() as u64 != self.size || sha256_hex(bytes) != self.sha256 {
            return Err("o arquivo baixado não bate com o anunciado".into());
        }
        self.authentic(pubkey_hex)
    }
}

/// O caminho com o sufixo colado no nome.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Onde fica o manifesto de `binary`.
pub fn sidecar(binary: &Path) -> PathBuf {
    with_suffix(binary, ".sig")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_only_untouched_builds_from_the_key() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let other = SigningKey::from_bytes(&[8; 32]);
        let public = hex_encode(key.verifying_key().as_bytes());
        let manifest = Manifest::sign(&key, "linux", "0.3.0", b"binario");
        assert!(manifest.verify(&public, b"binario").is_ok());
        assert!(manifest.authentic(&public).is_ok());
        assert!(Manifest { version: "9.9.9\x1b[2J".into(), ..manifest.clone() }.authentic(&public).is_err());
        assert!(manifest.verify(&public, b"adulterado").is_err());
        assert!(Manifest { version: "9.9.9".into(), ..manifest.clone() }.verify(&public, b"binario").is_err());
        assert!(Manifest::sign(&other, "linux", "0.3.0", b"binario").verify(&public, b"binario").is_err());
    }
}
