#!/bin/sh
set -eu
source_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
prefix="${LINUXPAINT_PREFIX:-$HOME/.local}"
app_dir="$prefix/share/linux-paint"
mkdir -p "$app_dir" "$prefix/bin" "$prefix/share/applications" "$prefix/share/icons/hicolor/256x256/apps" "$prefix/share/metainfo"
if [ "$source_dir" != "$app_dir" ]; then
    rm -rf "$app_dir"
    mkdir -p "$app_dir"
    cp -a "$source_dir/." "$app_dir/"
fi
cat > "$prefix/bin/linux-paint" <<EOF
#!/bin/sh
export LD_LIBRARY_PATH="$app_dir\${LD_LIBRARY_PATH:+:\$LD_LIBRARY_PATH}"
exec "$app_dir/linux-paint" "\$@"
EOF
chmod +x "$prefix/bin/linux-paint" "$app_dir/linux-paint"
cat > "$prefix/bin/classic-paint" <<EOF
#!/bin/sh
exec "$prefix/bin/linux-paint" "\$@"
EOF
chmod +x "$prefix/bin/classic-paint"
sed "s|^Exec=.*|Exec=\"$prefix/bin/linux-paint\" %f|" \
    "$app_dir/io.github.DjaboDev.LinuxPaint.desktop" \
    > "$prefix/share/applications/io.github.DjaboDev.LinuxPaint.desktop"
cp "$app_dir/linux-paint.png" "$prefix/share/icons/hicolor/256x256/apps/io.github.DjaboDev.LinuxPaint.png"
if [ -f "$app_dir/io.github.DjaboDev.LinuxPaint.metainfo.xml" ]; then
    cp "$app_dir/io.github.DjaboDev.LinuxPaint.metainfo.xml" "$prefix/share/metainfo/io.github.DjaboDev.LinuxPaint.metainfo.xml"
fi
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database "$prefix/share/applications" || true; fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -f -t "$prefix/share/icons/hicolor" || true; fi
printf 'Linux Paint instalado em %s. Abra pelo menu de aplicativos ou rode linux-paint.\n' "$app_dir"
