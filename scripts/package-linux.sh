#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$ROOT/Cargo.toml")"
ARCH="$(uname -m)"
LABEL="LinuxPaint-${VERSION}-linux-${ARCH}"
APP_ID="io.github.DjaboDev.LinuxPaint"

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
# Copy ONNX Runtime shared libraries if bundled by ort copy-dylibs
find "$ROOT/target/release" -maxdepth 2 -name "libonnxruntime*.so*" -exec cp -a {} "$STAGE/" \; 2>/dev/null || true

cp "$ROOT/assets/linux-paint.png" "$STAGE/linux-paint.png"
cp "$ROOT/linux/install-packaged.sh" "$STAGE/install.sh"
chmod +x "$STAGE/install.sh" "$STAGE/linux-paint"
cp "$ROOT/linux/${APP_ID}.desktop" "$STAGE/${APP_ID}.desktop"
cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$STAGE/${APP_ID}.metainfo.xml"
cp "$ROOT/README.md" "$STAGE/README.md"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$STAGE/THIRD_PARTY_NOTICES.md"
cp "$ROOT/LICENSE" "$STAGE/LICENSE"

echo "==> Running packaged self-test..."
LD_LIBRARY_PATH="$STAGE${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" "$STAGE/linux-paint" --self-test

TAR_OUT="$RELEASES/${LABEL}.tar.gz"
tar -C "$ROOT/dist" -czf "$TAR_OUT" LinuxPaint
(cd "$RELEASES" && sha256sum "${LABEL}.tar.gz" > "${LABEL}.tar.gz.sha256")
echo "Created: $TAR_OUT ($(du -h "$TAR_OUT" | cut -f1))"

if command -v dpkg-deb >/dev/null 2>&1; then
    echo "==> Building .deb package..."
    DEB_STAGE="$ROOT/dist/deb-root"
    rm -rf "$DEB_STAGE"
    mkdir -p "$DEB_STAGE/DEBIAN" "$DEB_STAGE/opt/linux-paint" "$DEB_STAGE/usr/bin" \
             "$DEB_STAGE/usr/share/applications" "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps" \
             "$DEB_STAGE/usr/share/metainfo" "$DEB_STAGE/usr/share/doc/linux-paint"
    cp -a "$STAGE/." "$DEB_STAGE/opt/linux-paint/"
    cat > "$DEB_STAGE/usr/bin/linux-paint" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="/opt/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /opt/linux-paint/linux-paint "$@"
EOF
    chmod +x "$DEB_STAGE/usr/bin/linux-paint"
    cp "$ROOT/linux/${APP_ID}.desktop" "$DEB_STAGE/usr/share/applications/${APP_ID}.desktop"
    cp "$ROOT/assets/linux-paint.png" "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps/${APP_ID}.png"
    cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$DEB_STAGE/usr/share/metainfo/${APP_ID}.metainfo.xml"
    cp "$ROOT/LICENSE" "$DEB_STAGE/usr/share/doc/linux-paint/copyright"
    cp "$ROOT/THIRD_PARTY_NOTICES.md" "$DEB_STAGE/usr/share/doc/linux-paint/THIRD_PARTY_NOTICES.md"
    INSTALLED_KB="$(du -sk "$DEB_STAGE" | cut -f1)"
    cat > "$DEB_STAGE/DEBIAN/control" <<EOF
Package: linux-paint
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: DjaboDev <djabo@users.noreply.github.com>
Installed-Size: ${INSTALLED_KB}
Depends: libc6 (>= 2.35), libgtk-4-1 (>= 4.12), libcairo2, libpango-1.0-0
Description: Native Rust + GTK4 image editor with local background removal
 Linux Paint includes classic drawing tools, shapes, selections, and local AI cutout.
EOF
    DEB_OUT="$RELEASES/${LABEL}.deb"
    dpkg-deb --build --root-owner-group "$DEB_STAGE" "$DEB_OUT"
    (cd "$RELEASES" && sha256sum "${LABEL}.deb" > "${LABEL}.deb.sha256")
    echo "Created: $DEB_OUT ($(du -h "$DEB_OUT" | cut -f1))"
fi

if command -v rpmbuild >/dev/null 2>&1; then
    echo "==> Building .rpm package..."
    RPM_TOP="$ROOT/dist/rpmbuild"
    rm -rf "$RPM_TOP"
    mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
    RPM_PAY="$ROOT/dist/rpm-payload"
    rm -rf "$RPM_PAY"
    mkdir -p "$RPM_PAY/opt/linux-paint" "$RPM_PAY/usr/bin" \
             "$RPM_PAY/usr/share/applications" "$RPM_PAY/usr/share/icons/hicolor/256x256/apps" \
             "$RPM_PAY/usr/share/metainfo" "$RPM_PAY/usr/share/doc/linux-paint"
    cp -a "$STAGE/." "$RPM_PAY/opt/linux-paint/"
    cat > "$RPM_PAY/usr/bin/linux-paint" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="/opt/linux-paint${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /opt/linux-paint/linux-paint "$@"
EOF
    chmod +x "$RPM_PAY/usr/bin/linux-paint"
    cp "$ROOT/linux/${APP_ID}.desktop" "$RPM_PAY/usr/share/applications/${APP_ID}.desktop"
    cp "$ROOT/assets/linux-paint.png" "$RPM_PAY/usr/share/icons/hicolor/256x256/apps/${APP_ID}.png"
    cp "$ROOT/linux/${APP_ID}.metainfo.xml" "$RPM_PAY/usr/share/metainfo/${APP_ID}.metainfo.xml"
    cp "$ROOT/LICENSE" "$RPM_PAY/usr/share/doc/linux-paint/copyright"
    cp "$ROOT/THIRD_PARTY_NOTICES.md" "$RPM_PAY/usr/share/doc/linux-paint/THIRD_PARTY_NOTICES.md"
    tar -C "$RPM_PAY" -czf "$RPM_TOP/SOURCES/payload.tar.gz" .
    cat > "$RPM_TOP/SPECS/linux-paint.spec" <<EOF
%global __strip /bin/true
%global debug_package %{nil}
Name: linux-paint
Version: ${VERSION}
Release: 1
Summary: Native Rust + GTK4 image editor with local background removal
License: MIT
URL: https://github.com/DjaboDev/Linux-Paint
Source0: payload.tar.gz
BuildArch: ${ARCH}
AutoReqProv: no
Requires: gtk4 >= 4.12
%description
Linux Paint includes drawing tools, shapes, selections, and local AI cutout.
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
    (cd "$RELEASES" && sha256sum "${LABEL}.rpm" > "${LABEL}.rpm.sha256")
    echo "Created: $RPM_OUT ($(du -h "$RPM_OUT" | cut -f1))"
fi
