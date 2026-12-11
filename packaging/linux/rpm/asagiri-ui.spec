# Optional desktop window for Asagiri on a Linux host (`asagiri-ui`).
# Packaged separately from `asagiri` so default installs remain headless (#532).
%global debug_package %{nil}
%global __strip /bin/true
%global __brp_mangle_shebangs %{nil}

Name:           asagiri-ui
Version:        %{asagiri_version}
Release:        1%{?dist}
Summary:        Desktop window for Asagiri (Docker API container runtime)
License:        Apache-2.0
URL:            https://runkiri.com
Source0:        asagiri-window
Source1:        asagiri.desktop
Source2:        dev.asagiri.Asagiri.metainfo.xml
Source3:        asagiri-app-icon.svg
Source4:        asagiri-app-icon-16.png
Source5:        asagiri-app-icon-32.png
Source6:        asagiri-app-icon-64.png
Source7:        asagiri-app-icon-128.png
Source8:        asagiri-app-icon-256.png
Source9:        asagiri-app-icon-512.png
Source10:       LICENSE
Source11:       NOTICE
BuildArch:      %{asagiri_arch}
AutoReq:        no
Requires:       asagiri-engine = %{version}-%{release}
Requires:       gtk3
Requires:       webkit2gtk4.1
Recommends:     polkit
Conflicts:      asagiri < %{version}-%{release}

%description
Desktop window, application launcher, icons, and system tray integration for
Asagiri (`asagiri ui`).

%prep

%build

%install
install -D -m 755 %{SOURCE0} %{buildroot}/usr/lib/asagiri/asagiri-window
install -D -m 644 %{SOURCE1} %{buildroot}%{_datadir}/applications/asagiri.desktop
install -D -m 644 %{SOURCE2} %{buildroot}%{_datadir}/metainfo/dev.asagiri.Asagiri.metainfo.xml
install -D -m 644 %{SOURCE3} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/asagiri.svg
for s in 16 32 64 128 256 512; do
  install -D -m 644 %{_sourcedir}/asagiri-app-icon-$s.png %{buildroot}%{_datadir}/icons/hicolor/${s}x${s}/apps/asagiri.png
done
install -D -m 644 %{SOURCE10} %{buildroot}%{_licensedir}/%{name}/LICENSE
install -D -m 644 %{SOURCE11} %{buildroot}%{_licensedir}/%{name}/NOTICE

%preun
if [ "$1" -eq 0 ]; then
  for sig in TERM KILL; do
    pkill -$sig -f '^/usr/lib/asagiri/asagiri-window( |$)' >/dev/null 2>&1 || :
    [ "$sig" = KILL ] || sleep 1
  done
fi
exit 0

%files
%license %{_licensedir}/%{name}/LICENSE
%license %{_licensedir}/%{name}/NOTICE
%dir /usr/lib/asagiri
/usr/lib/asagiri/asagiri-window
%{_datadir}/applications/asagiri.desktop
%{_datadir}/icons/hicolor/*/apps/asagiri.*
%{_datadir}/metainfo/dev.asagiri.Asagiri.metainfo.xml

%changelog
* Sun Oct 25 2026 Asagiri <kiri@canestack.com> - %{asagiri_version}-1
- Split desktop window into optional asagiri-ui package
