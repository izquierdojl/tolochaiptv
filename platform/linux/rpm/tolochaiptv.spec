# Packages the binary that build.sh compiled; `root` and `version` come from it.
%global debug_package %{nil}
%global id io.github.izquierdojl.TolochaIPTV

Name:           tolochaiptv
Version:        %{version}
Release:        1%{?dist}
Summary:        Lightweight IPTV player
License:        GPL-3.0-or-later
URL:            https://github.com/izquierdojl/tolochaiptv
# Loaded at run time, so not found in the binary.
Requires:       fontconfig libglvnd-egl libglvnd-glx libwayland-client libwayland-cursor
Requires:       libwayland-egl libX11-xcb libXcursor libXi libXrandr libxkbcommon
Requires:       libxkbcommon-x11

%description
Plays the channels of your M3U playlists. It includes no channels or playlists.

%install
install -Dm755 %{root}/target/release/tolochaiptv %{buildroot}%{_bindir}/tolochaiptv
install -Dm644 %{root}/platform/linux/%{id}.desktop %{buildroot}%{_datadir}/applications/%{id}.desktop
install -Dm644 %{root}/platform/linux/%{id}.metainfo.xml %{buildroot}%{_metainfodir}/%{id}.metainfo.xml
install -Dm644 %{root}/assets/branding/emblem.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{id}.svg
install -Dm644 %{root}/LICENSE %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%files
%license %{_datadir}/licenses/%{name}/LICENSE
%{_bindir}/tolochaiptv
%{_datadir}/applications/%{id}.desktop
%{_metainfodir}/%{id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{id}.svg
