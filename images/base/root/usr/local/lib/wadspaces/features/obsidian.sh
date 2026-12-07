# Obsidian: its AppImage from GitHub's releases, unpacked to /opt/obsidian (no
# FUSE needed), with the libraries Electron needs from Fedora. Later versions
# it downloads itself, into the wadspace's ~/.config/obsidian.
case "$(uname -m)" in
    x86_64) obs_asset='/Obsidian-[0-9.]+\.AppImage$' ;;
    aarch64) obs_asset='/Obsidian-[0-9.]+-arm64\.AppImage$' ;;
    *) echo "obsidian: no build for $(uname -m)" >&2; exit 1 ;;
esac
dnf_install nss gtk3 alsa-lib mesa-libgbm libsecret libnotify libXScrnSaver cups-libs at-spi2-atk xdg-utils
obs_url="$(github_latest_asset obsidianmd/obsidian-releases "${obs_asset}")"
obs_tmp="$(mktemp -d)"
curl -fsSL "${obs_url}" -o "${obs_tmp}/obsidian.AppImage"
chmod +x "${obs_tmp}/obsidian.AppImage"
(cd "${obs_tmp}" && ./obsidian.AppImage --appimage-extract > /dev/null)
mv "${obs_tmp}/squashfs-root" /opt/obsidian
chown -R root:root /opt/obsidian
chmod -R u+w,a+rX /opt/obsidian
sed -E 's|.*/Obsidian-([0-9.]+[0-9]).*|\1|' <<< "${obs_url}" > /opt/obsidian/wados-version
for obs_icon in /opt/obsidian/usr/share/icons/hicolor/*/apps/obsidian.png; do
    install -Dm644 "${obs_icon}" "/usr/share/${obs_icon#/opt/obsidian/usr/share/}"
done
! ldd /opt/obsidian/obsidian | grep 'not found'
# As the other Electron apps: --no-sandbox, Wayland under labwc, no keyring.
wadspaces-wrap-electron /opt/obsidian/obsidian /usr/local/bin/obsidian --password-store=basic
cat > /usr/share/applications/md.obsidian.Obsidian.desktop <<'DESK'
[Desktop Entry]
Type=Application
Name=Obsidian
Comment=Markdown notes and long-form writing
Exec=/usr/local/bin/obsidian %U
Icon=obsidian
Terminal=false
Categories=Office;
MimeType=x-scheme-handler/obsidian;
StartupWMClass=obsidian
DESK
add_desktop_entry obsidian md.obsidian.Obsidian.desktop
rm -rf "${obs_tmp}"
unset obs_asset obs_url obs_tmp obs_icon
