# Built by `cargo xtask package` from an already verified release binary.
Name:           wrapper
Version:        %{wrapper_version}
Release:        1
Summary:        Share a terminal with your own paired devices
License:        LicenseRef-Cupola-Wrapper-1.0
URL:            https://wrapper.sh

# Ship the release binary byte for byte, readable by any RPM 4.14+ system.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none
%global _binary_payload w9.xzdio
%global _binary_filedigest_algorithm 8

%description
Wrapper shares a local terminal session with devices you pair yourself.
It runs entirely on your own computers.

%install
install -Dpm0755 %{wrapper_binary} %{buildroot}%{_bindir}/wrapper
install -Dpm0644 %{wrapper_license} %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%files
%license %{_datadir}/licenses/%{name}/LICENSE
%{_bindir}/wrapper
