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

No game data is part of the release. On Linux, the client needs glibc 2.34 or later and a Vulkan or OpenGL driver. The packages of a distribution bring the libraries of the client; the archive for any Linux expects them on the system: ALSA (`libasound.so.2`), libxkbcommon, and those of Wayland or of X11 (`libX11`, `libX11-xcb`, `libxcb`, `libXcursor`, `libXi`, `libxkbcommon-x11`).

## Install

```bash
sudo apt install ./playdqmj1_amd64.deb
sudo dnf install ./playdqmj1.x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./playdqmj1.x86_64.rpm
sudo pacman -U ./playdqmj1-x86_64.pkg.tar.zst
tar -xzf playdqmj1-linux-x86_64.tar.gz
playdqmj1-linux-x86_64/bin/playdqmj1
```

On Windows, the installer needs no administrator rights and installs into `%LOCALAPPDATA%\Programs\PlayDQMJ1`. `/S` installs without a window and ends with code 2 when it is refused, for example while the client runs. `uninstall.exe /S` in that folder removes the client without a window, or changes nothing while it runs. Both keep the settings in `%APPDATA%\PlayDQMJ1`.

On macOS, open the disk image and move the application to Applications.

The Windows and macOS files carry no publisher signature, so the first launch asks for a confirmation: [More info, then Run anyway](https://learn.microsoft.com/windows/apps/package-and-deploy/publish-first-app) on Windows, [Privacy & Security, then Open Anyway](https://support.apple.com/102445) on macOS. A computer whose policy refuses unsigned applications can run the [browser version](https://play.dqmj1.wiki).

## Verification

```bash
repo=@REPOSITORY@
tag=v@VERSION@
file=playdqmj1-linux-x86_64.tar.gz
base=https://github.com/$repo/releases/download/$tag
for name in "$file" "$file.sigstore.json" SHA256SUMS SHA256SUMS.asc; do
  curl -fsSLO "$base/$name"
done
curl -fsSLO https://security.dqmj1.wiki/release.asc
gpg --show-keys --with-fingerprint release.asc
```

The last command must show the primary fingerprint of the release key, also given at [security.dqmj1.wiki](https://security.dqmj1.wiki): compare them. Stop if it says that the key is revoked or expired.

`7AF3 AFFC F710 2D5D 244F  1D6F 73F4 573A 6E27 8260`

Then check the signature with this key alone, the checksum and the provenance:

```bash
workflow=https://github.com/$repo/.github/workflows/release.yml
gpg --dearmor < release.asc > release.gpg &&
  gpgv --keyring ./release.gpg SHA256SUMS.asc SHA256SUMS &&
  sha256sum --check --ignore-missing SHA256SUMS &&
  gh attestation verify "$file" --bundle "$file.sigstore.json" \
    --repo "$repo" --cert-identity "$workflow@refs/tags/$tag"
```

Each command runs only when the one before succeeds. The file is verified when the last one succeeds.
