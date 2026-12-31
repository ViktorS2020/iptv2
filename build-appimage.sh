#!/usr/bin/env bash
set -e

cd "$(dirname "$0")"

echo "🔨 1/5. Збірка фронтенду..."
npm run build

# Перевірка, що dist/ створено
if [ ! -d dist ] || [ -z "$(ls -A dist)" ]; then
  echo "❌ dist/ порожній — npm run build не спрацював"
  exit 1
fi

echo "🔨 2/5. Збірка Rust (release)..."
(cd src-tauri && cargo build --release --features custom-protocol)

# Перевірка, що бінарник створено
if [ ! -f src-tauri/target/release/iptv2 ]; then
  echo "❌ Бінарник не знайдено — cargo build --release не спрацював"
  exit 1
fi

echo "🔨 3/5. Копіювання у AppDir..."
mkdir -p build/appimage/IPTV2.AppDir/usr/bin
mkdir -p build/appimage/IPTV2.AppDir/usr/share/dist

cp src-tauri/target/release/iptv2 build/appimage/IPTV2.AppDir/usr/bin/iptv2-bin
cp -r dist/* build/appimage/IPTV2.AppDir/usr/share/dist/
rm -rf build/appimage/IPTV2.AppDir/dist
cp -r dist build/appimage/IPTV2.AppDir/dist

cat > build/appimage/IPTV2.AppDir/iptv2.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=IPTV2
Exec=AppRun
Icon=iptv2
Categories=AudioVideo;Video;
Terminal=false
EOF

printf '<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><rect width="128" height="128" rx="24" fill="#0b0e14"/><circle cx="64" cy="64" r="36" fill="none" stroke="#00e676" stroke-width="10"/></svg>\n' > build/appimage/IPTV2.AppDir/iptv2.svg
cp build/appimage/IPTV2.AppDir/iptv2.svg build/appimage/IPTV2.AppDir/.DirIcon

cat > build/appimage/IPTV2.AppDir/AppRun <<'APPRUN_EOF'
#!/usr/bin/env bash

this_dir="$(readlink -f "$(dirname "$0")")"

# Портативна папка для даних (поруч з .AppImage)
if [ -n "$APPIMAGE" ]; then
  APPIMAGE_DIR="$(dirname "$(readlink -f "$APPIMAGE")")"
else
  APPIMAGE_DIR="$(dirname "$this_dir")"
fi
export IPTV2_DATA="$APPIMAGE_DIR/IPTV2-data"

# WebKitGTK фікси для AppImage (запобігає білому екрану)
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1

# GStreamer плагіни з системи (AppImage їх не містить)
if [ -d /usr/lib/x86_64-linux-gnu/gstreamer-1.0 ]; then
  export GST_PLUGIN_PATH="/usr/lib/x86_64-linux-gnu/gstreamer-1.0${GST_PLUGIN_PATH:+:$GST_PLUGIN_PATH}"
  export GST_PLUGIN_SYSTEM_PATH="/usr/lib/x86_64-linux-gnu/gstreamer-1.0${GST_PLUGIN_SYSTEM_PATH:+:$GST_PLUGIN_SYSTEM_PATH}"
fi

# Перевірка залежностей — БЕЗ pkexec/sudo, лише інструкції
MISSING_PKGS=""
for cmd in ffmpeg mpv yt-dlp; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    MISSING_PKGS="$MISSING_PKGS $cmd"
  fi
done
if [ -n "$MISSING_PKGS" ]; then
  echo "⚠️  Не знайдено:$MISSING_PKGS"
  echo "   Встановіть: sudo apt install -y ffmpeg mpv yt-dlp"
fi

exec "$this_dir/usr/bin/iptv2-bin" "$@"
APPRUN_EOF
chmod +x build/appimage/IPTV2.AppDir/AppRun

echo "🔨 4/5. Перевірка AppRun..."
if grep -qE '^[^#]*pkexec' build/appimage/IPTV2.AppDir/AppRun; then
  echo "⚠️  AppRun містить виклик pkexec — приберіть"
  exit 1
fi
echo "✅ AppRun чистий (без викликів pkexec)"

echo "🔨 5/5. Збірка AppImage..."
if ! command -v appimagetool >/dev/null 2>&1 && [ ! -f build/appimage/appimagetool ]; then
  curl -fsSL -o build/appimage/appimagetool "https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage"
  chmod +x build/appimage/appimagetool
fi

if [ ! -s build/appimage/appimagetool ]; then
  echo "❌ Не вдалося завантажити appimagetool"
  exit 1
fi

APPIMAGETOOL="$(command -v appimagetool || echo build/appimage/appimagetool)"
ARCH=x86_64 "$APPIMAGETOOL" --no-appstream build/appimage/IPTV2.AppDir build/IPTV2-x86_64.AppImage

echo ""
ls -lh build/IPTV2-x86_64.AppImage
echo ""
mkdir -p build/IPTV2-data/backups
echo "📁 Портативна папка: build/IPTV2-data/"
echo "📦 Версія: $(git describe --tags --always 2>/dev/null || echo 'unknown')"
echo "📦 Дата: $(date -Iseconds)"
echo "✅ Готово: build/IPTV2-x86_64.AppImage"