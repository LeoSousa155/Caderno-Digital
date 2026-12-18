# Packaging

Source files used by `.github/workflows/release.yml` to build installers for each platform.

- `windows/CadernoDigital.wxs`: WiX Toolset 3.14 definition for the per-user MSI installer.
  - Includes a custom "Pasta dos Cadernos" page that stores the chosen notebooks directory in
    `CADERNO_DIGITAL_NOTEBOOKS_DIR` and `HKCU\Software\CadernoDigital`.
  - Adds Start Menu shortcuts for launching and uninstalling the app. The app is also listed in
    Windows "Apps & features".
  - Builds with `candle.exe` and `light.exe` (`-ext WixUIExtension`), taking the version, exe path
    and icon path as preprocessor variables (`Version`, `ExePath`, `IconPath`).
- `linux/build_deb.sh`: builds a Debian/Ubuntu `.deb` with the binary in `/usr/bin`, a desktop
  entry, the application icon and the `caderno-digital-uninstall` helper.
  - Uninstall with `sudo apt remove caderno-digital`, the distribution software manager, or
    `caderno-digital-uninstall`.
- `macos/build_pkg.sh`: builds a macOS `.app` bundle and `.pkg` installer using `pkgbuild`, `sips`
  and `iconutil`.
  - Installs `Caderno Digital.app` and `Desinstalar Caderno Digital.command` into `/Applications`.
  - Uninstall by running `/Applications/Desinstalar Caderno Digital.command` or moving the app to
    the Trash. The command asks whether user data should also be removed.

All installers are produced in CI; no generated installer artifacts are committed to the repository.
