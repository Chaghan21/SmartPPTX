#!/usr/bin/env bash
# Bygger en minimal, statisk ffmpeg.exe för SmartPPTX.
# Korskompilerar på Linux (Ubuntu) till 64-bitars Windows med mingw-w64.
#
# Bara det SmartPPTX använder kommer med:
#   in:      bildfiler (png, jpeg, bmp, webp, tiff) via image2
#            ljudfiler (mp3, m4a/aac, wav, flac, ogg/opus, wma, aiff)
#   filter:  scale, pad, setsar, fps, format, xfade, concat
#            aformat, aresample, apad, atrim, afade, asetpts
#   ut:      H.264 (libx264) + AAC (ffmpegs egen kodare) i MP4
#
# Krav (Ubuntu): sudo apt install mingw-w64 nasm make pkg-config git curl
# Användning:    ffmpeg/build.sh          -> ffmpeg-build/out/ffmpeg.exe
set -euo pipefail

FFMPEG_VERSION="${FFMPEG_VERSION:-n8.0.1}"
X264_BRANCH="${X264_BRANCH:-stable}"
ZLIB_VERSION="${ZLIB_VERSION:-1.3.1}"

HOST=x86_64-w64-mingw32
ROOT="$(pwd)/ffmpeg-build"
SRC="$ROOT/src"
PREFIX="$ROOT/prefix"
OUT="$ROOT/out"
JOBS="$(nproc)"

rm -rf "$ROOT"
mkdir -p "$SRC" "$PREFIX" "$OUT"
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig"

echo "== zlib $ZLIB_VERSION (behövs av png- och tiff-avkodarna)"
cd "$SRC"
curl -fsSL "https://github.com/madler/zlib/releases/download/v$ZLIB_VERSION/zlib-$ZLIB_VERSION.tar.gz" | tar xz
cd "zlib-$ZLIB_VERSION"
make -f win32/Makefile.gcc PREFIX="$HOST-" -j"$JOBS" libz.a
# Inte 'make install': den bygger även DLL-resurser (windres). Bara det statiska biblioteket behövs.
mkdir -p "$PREFIX/include" "$PREFIX/lib"
cp zlib.h zconf.h "$PREFIX/include/"
cp libz.a "$PREFIX/lib/"

echo "== x264 ($X264_BRANCH)"
cd "$SRC"
git clone --depth 1 -b "$X264_BRANCH" https://code.videolan.org/videolan/x264.git
cd x264
./configure --host="$HOST" --cross-prefix="$HOST-" --prefix="$PREFIX" \
    --enable-static --disable-cli --enable-strip \
    --bit-depth=8 --chroma-format=420 \
    --disable-opencl --disable-avs --disable-swscale --disable-lavf \
    --disable-ffms --disable-gpac --disable-lsmash
make -j"$JOBS"
make install
X264_REV="$(git rev-parse --short HEAD)"

echo "== FFmpeg $FFMPEG_VERSION"
cd "$SRC"
git clone --depth 1 -b "$FFMPEG_VERSION" https://github.com/FFmpeg/FFmpeg.git ffmpeg
cd ffmpeg
CONFIGURE_FLAGS=(
    --prefix="$PREFIX" --arch=x86_64 --target-os=mingw32 --cross-prefix="$HOST-"
    --pkg-config=pkg-config --pkg-config-flags=--static
    --extra-cflags="-I$PREFIX/include"
    --extra-ldflags="-L$PREFIX/lib -static -static-libgcc"
    --enable-gpl
    --disable-everything --disable-autodetect
    --disable-debug --disable-doc --disable-network
    --disable-ffplay --disable-ffprobe --disable-avdevice
    --enable-w32threads
    --enable-zlib --enable-libx264
    --enable-protocol=file,pipe
    --enable-demuxer=image2,mp3,mov,aac,wav,flac,ogg,asf,aiff
    --enable-decoder=png,mjpeg,bmp,webp,tiff
    --enable-decoder=mp3float,aac,alac,flac,vorbis,opus,wmav1,wmav2
    --enable-decoder=pcm_s16le,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,pcm_s16be,pcm_s24be
    --enable-parser=png,mjpeg,webp,bmp,mpegaudio,aac,flac,vorbis,opus
    --enable-encoder=libx264,aac
    --enable-muxer=mp4
    --enable-filter=scale,pad,setsar,fps,format,xfade,concat,null,trim,setpts,settb
    --enable-filter=anull,aformat,aresample,apad,atrim,afade,asetpts
)
./configure "${CONFIGURE_FLAGS[@]}"
make -j"$JOBS"
"$HOST-strip" -o "$OUT/ffmpeg.exe" ffmpeg.exe

echo "== Licenser och bygginfo"
cp COPYING.GPLv2 "$OUT/LICENSE-ffmpeg-GPLv2.txt"
cp "$SRC/x264/COPYING" "$OUT/LICENSE-x264.txt"
cp "$SRC/zlib-$ZLIB_VERSION/LICENSE" "$OUT/LICENSE-zlib.txt"
{
    echo "SmartPPTX minimal ffmpeg"
    echo "FFmpeg:  $FFMPEG_VERSION ($(git rev-parse --short HEAD))  https://github.com/FFmpeg/FFmpeg"
    echo "x264:    $X264_BRANCH ($X264_REV)  https://code.videolan.org/videolan/x264"
    echo "zlib:    $ZLIB_VERSION  https://github.com/madler/zlib"
    echo "Storlek: $(stat -c %s "$OUT/ffmpeg.exe") byte"
    echo "SHA-256: $(sha256sum "$OUT/ffmpeg.exe" | cut -d' ' -f1)"
    echo
    echo "configure:"
    printf '  %s\n' "${CONFIGURE_FLAGS[@]}"
    echo
    echo "DLL-beroenden (ska bara vara Windows systembibliotek):"
    "$HOST-objdump" -p "$OUT/ffmpeg.exe" | grep -i "DLL Name" | sed 's/^/  /'
    echo
    echo "Licens: GPL v2 eller senare (på grund av x264). Källkoden finns på adresserna"
    echo "ovan och byggs exakt med ffmpeg/build.sh i SmartPPTX-repot."
} > "$OUT/BUILDINFO.txt"

cat "$OUT/BUILDINFO.txt"
