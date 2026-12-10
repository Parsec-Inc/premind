# Empacota o binário estático da release (scripts/package.sh rpm troca @VERSION@).
%global debug_package %{nil}

Name:           premind
Version:        @VERSION@
Release:        1%{?dist}
Summary:        Lembretes pelo terminal que insistem até você confirmar
License:        LicenseRef-Proprietary
URL:            https://github.com/Parsec-Inc/premind
Source0:        premind-linux
ExclusiveArch:  x86_64
Requires:       /usr/bin/notify-send
Requires:       curl
Recommends:     (/usr/bin/canberra-gtk-play or /usr/bin/pw-play or /usr/bin/paplay)

%description
Lembretes pelo terminal (CLI e TUI). Quando vence, notifica de novo a cada
intervalo até você confirmar com a senha de duas palavras.

%install
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/premind

%files
%{_bindir}/premind
