# Features still to port

Phase 1 ported `cpp`, `rust`, `nodejs`, `python` and `vscode`
(`root/usr/local/lib/wadspaces/features/`), and phase 11 `claude-code`; `ori`
(OpenRouter's coding agent, a standalone release binary) is a feature of the
catalog's own, not v1's. Krita isn't a feature: it is the
RPM app `rpm-krita` (`wadspaces-dnf krita --desktop org.kde.krita.desktop
krita`). Each script's `need` lines must match `crates/wad-gen/src/recipes.rs`,
which has a test that checks them. The table lists v1's other features
(`wadspaces-old/images/base/root/usr/local/lib/wadspaces/features/`), for later
phases. `firebase` and `go` (retired from the catalog) are not coming back.

| Feature | v1 | On Fedora 44 |
|---|---|---|
| `git` | git + git-lfs | No wad-gen recipe yet. The base has git-core; add `git-lfs` if a recipe asks for it |
| `electron-deps` | Electron's libraries on a minimal Debian | Only needed for AppImages and tarballs, since Fedora's RPMs bring their own: nss, gtk3, alsa-lib, mesa-libgbm, libsecret, libnotify, libXScrnSaver, cups-libs, at-spi2-atk |
| `chrome` | Google's .deb + `--no-sandbox` wrapper | Google's RPM repository (dl.google.com/linux/chrome/rpm), the same wrapper (`wadspaces-wrap-electron`) |
| `claude-code` | `npm install -g` + its icon | done (phase 11): the native build (claude.ai/install.sh), no `nodejs` |
| `obsidian` | AppImage, extracted to /opt | done: the same, with Electron's libraries from Fedora in its own script |
| `tiled` | AppImage | Fedora's `tiled` (`rpm-tiled`) |
| `libresprite` | AppImage | the same AppImage |
| `audacity` | AppImage | Fedora's `audacity` (`rpm-audacity`), or the AppImage |
| `openshot` | Debian's openshot-qt | not in Fedora (RPM Fusion): decide |
| `steam` | Valve's .deb, i386 graphics | RPM Fusion nonfree with i686 Mesa: decide |
| `dolphin` | linuxserver's build, staged by build.sh | Fedora's `dolphin-emu` (`rpm-dolphin`, with no staging) |
| `android` | Temurin, Gradle, the SDK's command-line tools | the same downloads; Fedora's `java-latest-openjdk` could replace Temurin |
| `android-studio` | Google's tarball in /opt | the same |
| `gcloud` | Google Cloud's apt repository | Google Cloud's yum repository |
| `hplip` | hplip + cups-client | Fedora's `hplip` + `cups-client` |

The browser came in phase 5: WadBrowser (`apps/wadbrowser`) is in the base,
with `wadspaces-webapp` (web apps' launchers) and the link handlers.
