#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$ROOT/Cargo.toml")"
ARCH="$(uname -m)"
LABEL="LinuxPaint-${VERSION}-linux-${ARCH}"
APP_ID="io.github.DjaboDev.LinuxPaint"
FLATPAK_RUNTIME_BRANCH="50"
REQUIRE_ALL="${REQUIRE_ALL_PACKAGES:-0}"

cd "$ROOT"

echo "==> Running unit tests..."
cargo test --workspace

echo "==> Building release binary..."
cargo build --release --workspace

STAGE="$ROOT/dist/LinuxPaint"
RELEASES="$ROOT/release"
rm -rf "$STAGE"
mkdir -p "$STAGE" "$RELEASES"

cp "$ROOT/target/release/linux-paint" "$STAGE/linux-paint"
# Copy ONNX Runtime shared libraries if bundled dynamically
find "$ROOT/target/release" -maxdepth 2 -name "libonnxruntime*.so*" -exec cp -a {} "$STAGE/" \; 2>/dev/null || true

# Produce a crisp 256x256 PNG icon for hicolor/256x256, Flatpak, and AppImage
if command -v python3 >/dev/null 2>&1 && python3 -c "import PIL" 2>/dev/null; then
    python3 -c "from PIL import Image; Image.open('$ROOT/assets/linux-paint.png').convert('RGBA').resize((256, 256), Image.Resampling.LANCZOS).save('$STAGE/linux-paint.png')"
elif command -v magick >/dev/null 2>&1; then
    magick "$ROOT/assets/linux-paint.png" -resize 256x256 "$STAGE/linux-paint.png"
elif command -v convert >/dev/null 2>&1; then
    convert "$ROOT/assets/linux-paint.png" -resize 256x256 "$STAGE/linux-paint.png"
else
    cp "$ROOT/assets/linux-paint.png" "$STAGE/linux-paint.png"
fi

cp "$ROOT/linux/install-packaged.sh" "$STAGE/install.sh"
chmod +x "$STAGE/install.sh" "$STAGE/linux-paint"
cp "$ROOT/linux/${APP_ID}.desktop" "$STAGE/${APP_ID}.desktop"
cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$STAGE/${APP_ID}.metainfo.xml"
cp "$ROOT/README.md" "$STAGE/README.md"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$STAGE/THIRD_PARTY_NOTICES.md"
cp "$ROOT/LICENSE" "$STAGE/LICENSE"

echo "==> Running packaged self-test..."
LD_LIBRARY_PATH="$STAGE${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$STAGE/linux-paint" --self-test

# ---------------------------------------------------------------------------
# 1. Portable .tar.gz archive
# ---------------------------------------------------------------------------
TAR_OUT="$RELEASES/${LABEL}.tar.gz"
tar -C "$ROOT/dist" -czf "$TAR_OUT" LinuxPaint
(cd "$RELEASES" && sha256sum "${LABEL}.tar.gz" > "${LABEL}.tar.gz.sha256")
echo "Created: $TAR_OUT ($(du -h "$TAR_OUT" | cut -f1))"

# Helper to populate standard Linux FHS staging tree for .deb and .rpm
populate_fhs_tree() {
    local dest="$1"
    rm -rf "$dest"
    mkdir -p "$dest/opt/linux-paint" "$dest/usr/bin" \
             "$dest/usr/share/applications" "$dest/usr/share/icons/hicolor/256x256/apps" \
             "$dest/usr/share/metainfo" "$dest/usr/share/doc/linux-paint"
    cp -a "$STAGE/." "$dest/opt/linux-paint/"
    cat > "$dest/usr/bin/linux-paint" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="/opt/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /opt/linux-paint/linux-paint "$@"
EOF
    chmod +x "$dest/usr/bin/linux-paint"
    cp "$ROOT/linux/${APP_ID}.desktop" "$dest/usr/share/applications/${APP_ID}.desktop"
    cp "$STAGE/linux-paint.png" "$dest/usr/share/icons/hicolor/256x256/apps/${APP_ID}.png"
    cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$dest/usr/share/metainfo/${APP_ID}.metainfo.xml"
    cp "$ROOT/LICENSE" "$dest/usr/share/doc/linux-paint/copyright"
    cp "$ROOT/THIRD_PARTY_NOTICES.md" "$dest/usr/share/doc/linux-paint/THIRD_PARTY_NOTICES.md"
}

# ---------------------------------------------------------------------------
# 2. Debian / Ubuntu .deb package
# ---------------------------------------------------------------------------
if command -v dpkg-deb >/dev/null 2>&1; then
    echo "==> Building .deb package..."
    DEB_STAGE="$ROOT/dist/deb-root"
    populate_fhs_tree "$DEB_STAGE"
    mkdir -p "$DEB_STAGE/DEBIAN"
    INSTALLED_KB="$(du -sk "$DEB_STAGE" | cut -f1)"
    DEB_ARCH="amd64"
    if [ "$ARCH" = "aarch64" ]; then DEB_ARCH="arm64"; fi
    cat > "$DEB_STAGE/DEBIAN/control" <<EOF
Package: linux-paint
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: DjaboDev <djabo@users.noreply.github.com>
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.35), libgtk-4-1 (>= 4.12), libcairo2, libpango-1.0-0, libstdc++6
Description: Native Rust + GTK4 image editor with layers and local ONNX AI tools
 Linux Paint includes 10 artistic brushes, 24 editable shapes, multi-layer
 OpenRaster (.ora) support, and 100% local ONNX AI tools (Remove Background,
 Object Select, and Smart Erase).
EOF
    DEB_OUT="$RELEASES/${LABEL}.deb"
    dpkg-deb --build --root-owner-group "$DEB_STAGE" "$DEB_OUT"

    echo "==> Verifying .deb package..."
    DEB_VERIFY="$ROOT/dist/verify-deb"
    rm -rf "$DEB_VERIFY"
    mkdir -p "$DEB_VERIFY"
    dpkg-deb -x "$DEB_OUT" "$DEB_VERIFY"
    LD_LIBRARY_PATH="$DEB_VERIFY/opt/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
        "$DEB_VERIFY/opt/linux-paint/linux-paint" --self-test
    rm -rf "$DEB_VERIFY"

    (cd "$RELEASES" && sha256sum "${LABEL}.deb" > "${LABEL}.deb.sha256")
    echo "Created: $DEB_OUT ($(du -h "$DEB_OUT" | cut -f1))"
elif [ "$REQUIRE_ALL" = "1" ]; then
    echo "ERROR: dpkg-deb not found (REQUIRE_ALL_PACKAGES=1)" >&2
    exit 1
fi

# ---------------------------------------------------------------------------
# 3. Fedora / RHEL / openSUSE .rpm package
# ---------------------------------------------------------------------------
if command -v rpmbuild >/dev/null 2>&1; then
    echo "==> Building .rpm package..."
    RPM_TOP="$ROOT/dist/rpmbuild"
    rm -rf "$RPM_TOP"
    mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
    RPM_PAY="$ROOT/dist/rpm-payload"
    populate_fhs_tree "$RPM_PAY"
    tar -C "$RPM_PAY" -czf "$RPM_TOP/SOURCES/payload.tar.gz" .
    cat > "$RPM_TOP/SPECS/linux-paint.spec" <<EOF
%global __strip /bin/true
%global debug_package %{nil}
Name: linux-paint
Version: ${VERSION}
Release: 1
Summary: Native Rust + GTK4 image editor with layers and local ONNX AI tools
License: MIT
URL: https://github.com/DjaboDev/Linux-Paint
Source0: payload.tar.gz
BuildArch: ${ARCH}
AutoReqProv: no
Requires: gtk4 >= 4.12
%description
Linux Paint includes 10 artistic brushes, 24 editable shapes, multi-layer
OpenRaster (.ora) support, and 100% local ONNX AI tools (Remove Background,
Object Select, and Smart Erase).
%prep
%setup -q -c
%install
cp -a . %{buildroot}/
%files
/opt/linux-paint
/usr/bin/linux-paint
/usr/share/applications/${APP_ID}.desktop
/usr/share/icons/hicolor/256x256/apps/${APP_ID}.png
/usr/share/metainfo/${APP_ID}.metainfo.xml
/usr/share/doc/linux-paint
EOF
    rpmbuild -bb --define "_topdir $RPM_TOP" "$RPM_TOP/SPECS/linux-paint.spec"
    RPM_BUILT="$(find "$RPM_TOP/RPMS" -name '*.rpm' | head -n1)"
    RPM_OUT="$RELEASES/${LABEL}.rpm"
    cp "$RPM_BUILT" "$RPM_OUT"

    if command -v rpm2cpio >/dev/null 2>&1 && command -v cpio >/dev/null 2>&1; then
        echo "==> Verifying .rpm package..."
        RPM_VERIFY="$ROOT/dist/verify-rpm"
        rm -rf "$RPM_VERIFY"
        mkdir -p "$RPM_VERIFY"
        (cd "$RPM_VERIFY" && rpm2cpio "$RPM_OUT" | cpio -idmu --quiet)
        LD_LIBRARY_PATH="$RPM_VERIFY/opt/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
            "$RPM_VERIFY/opt/linux-paint/linux-paint" --self-test
        rm -rf "$RPM_VERIFY"
    fi

    (cd "$RELEASES" && sha256sum "${LABEL}.rpm" > "${LABEL}.rpm.sha256")
    echo "Created: $RPM_OUT ($(du -h "$RPM_OUT" | cut -f1))"
elif [ "$REQUIRE_ALL" = "1" ]; then
    echo "ERROR: rpmbuild not found (REQUIRE_ALL_PACKAGES=1)" >&2
    exit 1
fi

# ---------------------------------------------------------------------------
# 4. Portable Type-2 .AppImage
# ---------------------------------------------------------------------------
if [ "$ARCH" = "x86_64" ] && { [ "${BUILD_APPIMAGE:-1}" = "1" ] || [ "$REQUIRE_ALL" = "1" ]; }; then
    echo "==> Building .AppImage package..."
    AI_WORK="$ROOT/dist/appimage"
    APPDIR="$AI_WORK/LinuxPaint.AppDir"
    TOOLS_DIR="$ROOT/dist/appimage-tools"
    rm -rf "$APPDIR"
    mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/metainfo" "$TOOLS_DIR"

    cp -a "$STAGE/." "$APPDIR/usr/bin/"
    cp "$ROOT/linux/${APP_ID}.desktop" "$APPDIR/${APP_ID}.desktop"
    cp "$STAGE/linux-paint.png" "$APPDIR/${APP_ID}.png"
    ln -sf "${APP_ID}.png" "$APPDIR/.DirIcon"
    cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$APPDIR/usr/share/metainfo/${APP_ID}.metainfo.xml"

    cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
set -eu
app_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export LD_LIBRARY_PATH="$app_dir/usr/bin${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$app_dir/usr/bin/linux-paint" "$@"
EOF
    chmod +x "$APPDIR/AppRun"

    APPIMAGETOOL="$TOOLS_DIR/appimagetool-x86_64.AppImage"
    RUNTIME="$TOOLS_DIR/runtime-x86_64"
    if [ ! -x "$APPIMAGETOOL" ]; then
        curl -fL --retry 3 -o "$APPIMAGETOOL" \
            "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
        chmod +x "$APPIMAGETOOL"
    fi
    if [ ! -f "$RUNTIME" ]; then
        curl -fL --retry 3 -o "$RUNTIME" \
            "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
        chmod +x "$RUNTIME"
    fi

    APPIMAGE_OUT="$RELEASES/${LABEL}.AppImage"
    ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 \
        "$APPIMAGETOOL" --runtime-file "$RUNTIME" --no-appstream "$APPDIR" "$APPIMAGE_OUT"
    chmod +x "$APPIMAGE_OUT"

    echo "==> Verifying .AppImage package..."
    APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE_OUT" --self-test

    (cd "$RELEASES" && sha256sum "${LABEL}.AppImage" > "${LABEL}.AppImage.sha256")
    echo "Created: $APPIMAGE_OUT ($(du -h "$APPIMAGE_OUT" | cut -f1))"
fi

# ---------------------------------------------------------------------------
# 5. Single-file .flatpak bundle (GNOME Platform)
# ---------------------------------------------------------------------------
has_flatpak_runtime() {
    command -v flatpak >/dev/null 2>&1 || return 1
    (flatpak --user info "org.gnome.Platform//${FLATPAK_RUNTIME_BRANCH}" >/dev/null 2>&1 \
        || flatpak --system info "org.gnome.Platform//${FLATPAK_RUNTIME_BRANCH}" >/dev/null 2>&1) \
    && (flatpak --user info "org.gnome.Sdk//${FLATPAK_RUNTIME_BRANCH}" >/dev/null 2>&1 \
        || flatpak --system info "org.gnome.Sdk//${FLATPAK_RUNTIME_BRANCH}" >/dev/null 2>&1)
}

if has_flatpak_runtime; then
    echo "==> Building .flatpak bundle (org.gnome.Platform//${FLATPAK_RUNTIME_BRANCH})..."
    FP_WORK="$ROOT/dist/flatpak"
    FP_APP="$FP_WORK/app"
    FP_REPO="$FP_WORK/repo"
    rm -rf "$FP_APP" "$FP_REPO"
    mkdir -p "$FP_WORK"

    flatpak build-init "$FP_APP" "$APP_ID" org.gnome.Sdk org.gnome.Platform "$FLATPAK_RUNTIME_BRANCH"
    mkdir -p "$FP_APP/files/lib/linux-paint" \
             "$FP_APP/files/bin" \
             "$FP_APP/files/share/applications" \
             "$FP_APP/files/share/icons/hicolor/256x256/apps" \
             "$FP_APP/files/share/metainfo"
    cp -a "$STAGE/." "$FP_APP/files/lib/linux-paint/"
    cat > "$FP_APP/files/bin/linux-paint" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="/app/lib/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /app/lib/linux-paint/linux-paint "$@"
EOF
    chmod +x "$FP_APP/files/bin/linux-paint"
    cp "$ROOT/linux/${APP_ID}.desktop" "$FP_APP/files/share/applications/${APP_ID}.desktop"
    cp "$STAGE/linux-paint.png" "$FP_APP/files/share/icons/hicolor/256x256/apps/${APP_ID}.png"
    cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$FP_APP/files/share/metainfo/${APP_ID}.metainfo.xml"

    flatpak build-finish "$FP_APP" \
        --command=linux-paint \
        --share=ipc \
        --share=network \
        --socket=wayland \
        --socket=fallback-x11 \
        --device=dri \
        --filesystem=home

    flatpak build-export "$FP_REPO" "$FP_APP" stable
    FP_OUT="$RELEASES/${LABEL}.flatpak"
    flatpak build-bundle "$FP_REPO" "$FP_OUT" "$APP_ID" stable \
        --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo

    echo "==> Verifying .flatpak bundle..."
    flatpak --user install --noninteractive --reinstall -y "$FP_OUT"
    if command -v dbus-run-session >/dev/null 2>&1; then
        dbus-run-session -- flatpak run "$APP_ID" --self-test
    else
        flatpak run "$APP_ID" --self-test
    fi

    (cd "$RELEASES" && sha256sum "${LABEL}.flatpak" > "${LABEL}.flatpak.sha256")
    echo "Created: $FP_OUT ($(du -h "$FP_OUT" | cut -f1))"
elif [ "$REQUIRE_ALL" = "1" ]; then
    echo "ERROR: flatpak with org.gnome.Platform//${FLATPAK_RUNTIME_BRANCH} & org.gnome.Sdk//${FLATPAK_RUNTIME_BRANCH} not found (REQUIRE_ALL_PACKAGES=1)" >&2
    exit 1
fi
