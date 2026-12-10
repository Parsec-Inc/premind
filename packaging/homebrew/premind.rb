# Fórmula do tap Parsec-Inc/homebrew-tap (scripts/package.sh brew troca @VERSION@ e @SHA256@).
class Premind < Formula
  desc "Lembretes pelo terminal que insistem até você confirmar"
  homepage "https://github.com/Parsec-Inc/premind"
  url "https://github.com/Parsec-Inc/premind/releases/download/@VERSION@/premind-@VERSION@-macos-universal.tar.gz"
  version "@VERSION@"
  sha256 "@SHA256@"

  def install
    bin.install "premind"
  end

  test do
    assert_match "premind", shell_output("#{bin}/premind --version")
  end
end
