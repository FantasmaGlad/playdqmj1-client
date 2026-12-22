## Files

| System | x86_64 | ARM64 |
| :--- | :--- | :--- |
| Debian, Ubuntu | `playdqmj1_amd64.deb` | `playdqmj1_arm64.deb` |
| Fedora, openSUSE | `playdqmj1.x86_64.rpm` | `playdqmj1.aarch64.rpm` |
| Arch | `playdqmj1-x86_64.pkg.tar.zst` | `playdqmj1-aarch64.pkg.tar.zst` |
| Any Linux | `playdqmj1-linux-x86_64.tar.gz` | `playdqmj1-linux-aarch64.tar.gz` |
| Windows 10 or later | `playdqmj1-windows-x86_64-setup.exe` | `playdqmj1-windows-aarch64-setup.exe` |
| macOS 14.2 or later | `playdqmj1-macos-x86_64.dmg` | `playdqmj1-macos-aarch64.dmg` |

`*.cdx.json` is the CycloneDX bill of materials of each target, `*.sigstore.json` the provenance attestation of each file. `SHA256SUMS` holds the checksums and `SHA256SUMS.asc` their signature by the release key.

No game data is part of the release. On Linux, the client needs glibc 2.36 or later and a Vulkan driver.

## Install

```bash
sudo apt install ./playdqmj1_amd64.deb
sudo dnf install ./playdqmj1.x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./playdqmj1.x86_64.rpm
sudo pacman -U ./playdqmj1-x86_64.pkg.tar.zst
tar -xzf playdqmj1-linux-x86_64.tar.gz && playdqmj1-linux-x86_64/bin/playdqmj1
```

On Windows, the installer needs no administrator rights and installs into `%LOCALAPPDATA%\Programs\PlayDQMJ1`. `/S` installs without a window, and `uninstall.exe /S` in that folder removes the client the same way. Both keep the settings in `%APPDATA%\PlayDQMJ1` and end with code 0, or 2 when they are refused, for example while the client runs.

On macOS, open the disk image and move the application to Applications.

The Windows and macOS files carry no publisher signature, so the first launch asks for a confirmation: [More info, then Run anyway](https://learn.microsoft.com/windows/apps/package-and-deploy/publish-first-app) on Windows, [Privacy & Security, then Open Anyway](https://support.apple.com/102445) on macOS. A computer whose policy refuses unsigned applications can run the [browser version](https://play.dqmj1.wiki).

## Verification

The primary fingerprint of the release key is `7AF3AFFCF7102D5D244F1D6F73F4573A6E278260`.

```bash
base=https://github.com/@REPOSITORY@/releases/download/v@VERSION@
file=playdqmj1-linux-x86_64.tar.gz
curl -fsSLO "$base/$file" -O "$base/$file.sigstore.json" -O "$base/SHA256SUMS" -O "$base/SHA256SUMS.asc"
curl -fsSL https://raw.githubusercontent.com/@REPOSITORY@/main/.github/release/playdqmj1-release-key.asc | gpg --import
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
gh attestation verify "$file" --bundle "$file.sigstore.json" --repo @REPOSITORY@ \
  --cert-identity "https://github.com/@REPOSITORY@/.github/workflows/release.yml@refs/tags/v@VERSION@"
```

`gpg --verify` must print `Good signature` and the fingerprint above.
