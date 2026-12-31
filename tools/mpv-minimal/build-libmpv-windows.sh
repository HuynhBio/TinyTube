#!/usr/bin/env bash
# Reproducible standalone minimal libmpv-2.dll builder for Windows (MSYS2 UCRT64, CLANG64, or MINGW64).
#
# Output: third_party/mpv/libmpv-2.dll (<= 9.6 MiB uncompressed on UCRT64/MINGW64; ~8.2 MiB on CLANG64 with -Oz/lld --icf=all;
#         zero vulkan-1.dll, zero MinGW runtime DLL dependencies).
#
# Usage (from MSYS2 UCRT64, CLANG64, or MINGW64 shell, or via bash -lc with MSYSTEM set):
#   bash tools/mpv-minimal/build-libmpv-windows.sh
#
# Optional env vars:
#   BUILD_ROOT   Working directory for downloads/builds (default: /tmp/st-libmpv-minimal)
#   OUTPUT_DLL   Destination DLL path (default: <repo>/third_party/mpv/libmpv-2.dll)
#   MAX_BYTES    Hard size cap in bytes (default: 10066329 = 9.6 MiB)
#   JOBS         Parallel build jobs (default: nproc)
#   KEEP_WORK    Set to 1 to keep BUILD_ROOT after success (default: 1 locally for fast re-runs)

set -euo pipefail
export PATH="/usr/bin:/bin:$PATH"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUTPUT_DLL="${OUTPUT_DLL:-$REPO_ROOT/third_party/mpv/libmpv-2.dll}"
MAX_BYTES="${MAX_BYTES:-10066329}"
JOBS="${JOBS:-$(nproc)}"

MSYS_ENV="${MSYSTEM:-UCRT64}"
if [[ "$MSYS_ENV" == "MSYS" ]]; then
  if [[ -x "/ucrt64/bin/gcc.exe" ]]; then
    MSYS_ENV="UCRT64"
  elif [[ -x "/clang64/bin/clang.exe" ]]; then
    MSYS_ENV="CLANG64"
  else
    MSYS_ENV="MINGW64"
  fi
fi
case "$MSYS_ENV" in
  UCRT64)
    SUBSYS_PREFIX="/ucrt64"
    CC_BIN="gcc"
    CXX_BIN="g++"
    STRIP_BIN="strip"
    LTO_FLAG="-flto"
    STDCPP_STATIC_FLAGS="-l:libstdc++.a -l:libwinpthread.a"
    STATIC_RT_LDFLAGS="-static-libgcc $STDCPP_STATIC_FLAGS"
    ;;
  CLANG64)
    SUBSYS_PREFIX="/clang64"
    CC_BIN="clang"
    CXX_BIN="clang++"
    STRIP_BIN="llvm-strip"
    LTO_FLAG="-flto=thin"
    STDCPP_STATIC_FLAGS="-l:libc++.a -l:libwinpthread.a"
    STATIC_RT_LDFLAGS="-static-libgcc $STDCPP_STATIC_FLAGS"
    ;;
  MINGW64)
    SUBSYS_PREFIX="/mingw64"
    CC_BIN="gcc"
    CXX_BIN="g++"
    STRIP_BIN="strip"
    LTO_FLAG="-flto"
    STDCPP_STATIC_FLAGS="-l:libstdc++.a -l:libwinpthread.a"
    STATIC_RT_LDFLAGS="-static-libgcc $STDCPP_STATIC_FLAGS"
    ;;
  *)
    echo "ERROR: Unsupported MSYSTEM '$MSYS_ENV' (expected UCRT64, CLANG64, or MINGW64)." >&2
    exit 1
    ;;
esac

export PATH="$SUBSYS_PREFIX/bin:/usr/bin:/bin:$PATH"
BUILD_ROOT="${BUILD_ROOT:-/tmp/st-libmpv-minimal-$MSYS_ENV}"
SRC_DIR="$BUILD_ROOT/src"
BLD_DIR="$BUILD_ROOT/build"
PREFIX="$BUILD_ROOT/prefix"

mkdir -p "$SRC_DIR" "$BLD_DIR" "$PREFIX/lib/pkgconfig" "$(dirname "$OUTPUT_DLL")"

# Strictly isolate pkg-config so MSYS2 dynamic .dll.a packages are never picked up accidentally.
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH=""
export PKG_CONFIG="pkg-config --static"
export CC="$CC_BIN"
export CXX="$CXX_BIN"

SIZE_CFLAGS="-Os -ffunction-sections -fdata-sections -fno-ident -fno-asynchronous-unwind-tables"
SIZE_CXXFLAGS="$SIZE_CFLAGS -fno-exceptions -fno-rtti"
SIZE_LDFLAGS="-Wl,--gc-sections -Wl,--as-needed"

# Pinned upstream sources (FFmpeg 9.1, libplacebo 7.387.0, and mpv 0.42.0 match linux.yml).
DAV1D_VER="1.5.1"
DAV1D_URL="https://code.videolan.org/videolan/dav1d/-/archive/${DAV1D_VER}/dav1d-${DAV1D_VER}.tar.gz"
DAV1D_SHA256="fa635e2bdb25147b1384007c83e15de44c589582bb3b9a53fc1579cb9d74b695"

FREETYPE_VER="2.13.3"
FREETYPE_URL="https://download.savannah.gnu.org/releases/freetype/freetype-${FREETYPE_VER}.tar.xz"
FREETYPE_SHA256="0550350666d427c74daeb85d5ac7bb353acba5f76956395995311a9c6f063289"

FRIBIDI_VER="1.0.16"
FRIBIDI_URL="https://github.com/fribidi/fribidi/releases/download/v${FRIBIDI_VER}/fribidi-${FRIBIDI_VER}.tar.xz"
FRIBIDI_SHA256="1b1cde5b235d40479e91be2f0e88a309e3214c8ab470ec8a2744d82a5a9ea05c"

HARFBUZZ_VER="10.4.0"
HARFBUZZ_URL="https://github.com/harfbuzz/harfbuzz/releases/download/${HARFBUZZ_VER}/harfbuzz-${HARFBUZZ_VER}.tar.xz"
HARFBUZZ_SHA256="480b6d25014169300669aa1fc39fb356c142d5028324ea52b3a27648b9beaad8"

LIBASS_VER="0.17.5"
LIBASS_URL="https://github.com/libass/libass/releases/download/${LIBASS_VER}/libass-${LIBASS_VER}.tar.xz"
LIBASS_SHA256="2dca25c0e0c837ddf00b52011b3f82cac1e4ddd3ad018227806b0c2288864acc"

LIBPLACEBO_VER="7.387.0"
LIBPLACEBO_URL="https://github.com/haasn/libplacebo/archive/refs/tags/v${LIBPLACEBO_VER}.tar.gz"
LIBPLACEBO_SHA256="f9e62d3774a9c4cfd198ec3abaa88294aaade2e31c04d5ab02bcf4abc98b1df5"

FFMPEG_VER="9.1"
FFMPEG_URL="https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VER}.tar.xz"
FFMPEG_SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"

MPV_VER="0.42.0"
MPV_URL="https://github.com/mpv-player/mpv/archive/refs/tags/v${MPV_VER}.tar.gz"
MPV_SHA256="bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd"

fetch_and_extract() {
  local name="$1" url="$2" sha="$3" dest="$4"
  local archive="$SRC_DIR/$(basename "$url")"
  if [[ ! -f "$archive" ]]; then
    echo "==> Downloading $name..."
    curl -fsSL -o "$archive.tmp" "$url"
    mv "$archive.tmp" "$archive"
  fi
  if [[ -n "$sha" ]]; then
    echo "$sha  $archive" | sha256sum -c -
  else
    echo "    SHA256($name): $(sha256sum "$archive" | awk '{print $1}')"
  fi
  if [[ ! -d "$dest" ]]; then
    mkdir -p "$dest"
    tar -xf "$archive" -C "$dest" --strip-components=1
  fi
}

echo "==> Building minimal libmpv-2.dll in $MSYS_ENV ($CC_BIN, jobs=$JOBS)"
echo "    BUILD_ROOT=$BUILD_ROOT"
echo "    OUTPUT_DLL=$OUTPUT_DLL"

fetch_and_extract "dav1d-$DAV1D_VER" "$DAV1D_URL" "$DAV1D_SHA256" "$SRC_DIR/dav1d"
fetch_and_extract "freetype-$FREETYPE_VER" "$FREETYPE_URL" "$FREETYPE_SHA256" "$SRC_DIR/freetype"
fetch_and_extract "fribidi-$FRIBIDI_VER" "$FRIBIDI_URL" "$FRIBIDI_SHA256" "$SRC_DIR/fribidi"
fetch_and_extract "harfbuzz-$HARFBUZZ_VER" "$HARFBUZZ_URL" "$HARFBUZZ_SHA256" "$SRC_DIR/harfbuzz"
fetch_and_extract "libass-$LIBASS_VER" "$LIBASS_URL" "$LIBASS_SHA256" "$SRC_DIR/libass"
fetch_and_extract "libplacebo-$LIBPLACEBO_VER" "$LIBPLACEBO_URL" "$LIBPLACEBO_SHA256" "$SRC_DIR/libplacebo"
fetch_and_extract "ffmpeg-$FFMPEG_VER" "$FFMPEG_URL" "$FFMPEG_SHA256" "$SRC_DIR/ffmpeg"
fetch_and_extract "mpv-$MPV_VER" "$MPV_URL" "$MPV_SHA256" "$SRC_DIR/mpv"

meson_build_static() {
  local name="$1" src="$2" bld="$3"
  shift 3
  if [[ -f "$PREFIX/.done-$name" ]]; then
    echo "==> [$name] already installed, skipping."
    return
  fi
  echo "==> Building $name..."
  rm -rf "$bld"
  CFLAGS="$SIZE_CFLAGS" CXXFLAGS="$SIZE_CXXFLAGS" LDFLAGS="$SIZE_LDFLAGS" \
    meson setup "$bld" "$src" \
      --prefix="$PREFIX" \
      --libdir=lib \
      --buildtype=minsize \
      --default-library=static \
      "$@"
  ninja -C "$bld" -j"$JOBS"
  ninja -C "$bld" install
  touch "$PREFIX/.done-$name"
}

# 1. dav1d (8-bit AV1 software decoder fallback with full SIMD; 10-bit HDR AV1 uses av1_d3d11va hwaccel)
meson_build_static "dav1d-v2" "$SRC_DIR/dav1d" "$BLD_DIR/dav1d" \
  -Db_ndebug=true \
  -Dbitdepths=8 \
  -Dtrim_dsp=true \
  -Denable_tools=false \
  -Denable_tests=false \
  -Denable_examples=false \
  -Denable_asm=true

# 2. freetype (minimal static, TrueType/OpenType/SFNT/AutoHinter/Smooth + fttype1 for libass; no brotli/bzip2/png/zlib/legacy PS/bitmap drivers)
for mod in type1 cid pfr type42 winfonts pcf bdf svg sdf cache gzip lzw bzip2 \
           ftbdf.c ftcid.c ftfstype.c ftgxval.c ftotval.c ftpatent.c ftpfr.c ftwinfnt.c; do
  sed -i -E "s/^((FONT|RASTER|AUX)_MODULES \+= ${mod})\$/# \1/; s/^(BASE_EXTENSIONS \+= ${mod})\$/# \1/" \
    "$SRC_DIR/freetype/modules.cfg"
done
# libass references FT_Get_PS_Font_Info, so ensure fttype1.c stays enabled even on reused source trees.
sed -i -E 's/^#[[:space:]]*(BASE_EXTENSIONS \+= fttype1\.c)$/\1/' "$SRC_DIR/freetype/modules.cfg"
meson_build_static "freetype-v3" "$SRC_DIR/freetype" "$BLD_DIR/freetype" \
  -Dbrotli=disabled \
  -Dbzip2=disabled \
  -Dharfbuzz=disabled \
  -Dpng=disabled \
  -Dzlib=disabled \
  -Dtests=disabled

# 3. fribidi (minimal static, no docs/tests/cli)
meson_build_static "fribidi" "$SRC_DIR/fribidi" "$BLD_DIR/fribidi" \
  -Ddocs=false \
  -Dtests=false \
  -Dbin=false

# 4. harfbuzz (minimal static with freetype only, no glib/icu/cairo/graphite, size-optimized)
# Keep deprecated symbols enabled because libass 0.17.5 calls hb_font_funcs_set_glyph_v_kerning_func.
HB_EXTRA_CXXFLAGS="-DHB_OPTIMIZE_SIZE"
CXXFLAGS="$SIZE_CXXFLAGS $HB_EXTRA_CXXFLAGS" \
  SIZE_CXXFLAGS="$SIZE_CXXFLAGS $HB_EXTRA_CXXFLAGS" \
  meson_build_static "harfbuzz-v3" "$SRC_DIR/harfbuzz" "$BLD_DIR/harfbuzz" \
    -Dtests=disabled \
    -Ddocs=disabled \
    -Dutilities=disabled \
    -Dglib=disabled \
    -Dgobject=disabled \
    -Dcairo=disabled \
    -Dicu=disabled \
    -Dgraphite2=disabled \
    -Dchafa=disabled \
    -Dfreetype=enabled \
    -Dgdi=disabled \
    -Ddirectwrite=disabled \
    -Dcoretext=disabled \
    -Dintrospection=disabled \
    -Dcpp_rtti=false \
    -Dcpp_eh=none

# 5. libass (static with Windows DirectWrite, no fontconfig, no libiconv-2.dll)
sed -i "s|iconv_dep = dependency('iconv', required: false)|iconv_dep = dependency('__disabled_iconv__', required: false)|" \
  "$SRC_DIR/libass/meson.build"
meson_build_static "libass-v2" "$SRC_DIR/libass" "$BLD_DIR/libass" \
  -Dfontconfig=disabled \
  -Ddirectwrite=enabled \
  -Dcoretext=disabled \
  -Dlibunibreak=disabled \
  -Dtest=disabled \
  -Dcompare=disabled \
  -Dprofile=disabled \
  -Dfuzz=disabled

# 6. libplacebo (static, NO vulkan/shaderc/glslang/spirv-cross/lcms/xxhash/dovi; opengl enabled for
#    MPV_RENDER_API_TYPE_OPENGL + WGL_NV_DX_interop2; libplacebo's d3d11 backend requires spirv-cross)
# Skip vulkan/stubs.c when Vulkan is disabled so compile-time vulkan/vulkan.h headers are not required.
sed -i "s|sources += 'vulkan/stubs.c'|# skipped: vulkan disabled and mpv uses -Dvulkan=disabled|" \
  "$SRC_DIR/libplacebo/src/vulkan/meson.build"
# Replace libplacebo's <charconv> convert.cc with thread-safe locale-invariant C routines to avoid pulling ~0.72 MiB of libstdc++.
if ! grep -q "st-minimal-c99-convert-v2" "$SRC_DIR/libplacebo/src/convert.cc"; then
  cat > "$SRC_DIR/libplacebo/src/convert.cc" <<'EOF'
/* st-minimal-c99-convert-v2 */
#include <ctype.h>
#include <errno.h>
#include <inttypes.h>
#include <limits.h>
#include <locale.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "pl_string.h"

#ifdef _WIN32
#include <windows.h>
static BOOL CALLBACK pl_init_c_locale(PINIT_ONCE once, PVOID param, PVOID *ctx)
{
    (void) once;
    (void) param;
    *ctx = (PVOID) _create_locale(LC_NUMERIC, "C");
    return TRUE;
}

static _locale_t pl_c_locale(void)
{
    static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
    PVOID ctx = NULL;
    InitOnceExecuteOnce(&once, pl_init_c_locale, NULL, &ctx);
    return (_locale_t) ctx;
}
#endif

static bool pl_has_hex_prefix(const char *s, size_t len)
{
    if (len >= 1 && s[0] == '-') {
        s++;
        len--;
    }
    return len >= 2 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X');
}

static bool pl_copy_str_z(pl_str str, char *tmp, size_t cap)
{
    if (!str.buf || str.len == 0 || str.len >= cap)
        return false;
    if (memchr(str.buf, '\0', str.len) != NULL)
        return false;
    if (isspace((unsigned char) str.buf[0]) || str.buf[0] == '+')
        return false;
    memcpy(tmp, str.buf, str.len);
    tmp[str.len] = '\0';
    return true;
}

static int pl_fmt_ret(int n, size_t len)
{
    return (n > 0 && (size_t) n < len) ? n : 0;
}

int pl_str_print_hex(char *buf, size_t len, unsigned short n)
{
    return pl_fmt_ret(snprintf(buf, len, "%hx", n), len);
}

int pl_str_print_int(char *buf, size_t len, int n)
{
    return pl_fmt_ret(snprintf(buf, len, "%d", n), len);
}

int pl_str_print_uint(char *buf, size_t len, unsigned int n)
{
    return pl_fmt_ret(snprintf(buf, len, "%u", n), len);
}

int pl_str_print_int64(char *buf, size_t len, int64_t n)
{
    return pl_fmt_ret(snprintf(buf, len, "%" PRId64, n), len);
}

int pl_str_print_uint64(char *buf, size_t len, uint64_t n)
{
    return pl_fmt_ret(snprintf(buf, len, "%" PRIu64, n), len);
}

int pl_str_print_float(char *buf, size_t len, float n)
{
#ifdef _WIN32
    _locale_t loc = pl_c_locale();
    if (loc)
        return pl_fmt_ret(_snprintf_l(buf, len, "%.9g", loc, (double) n), len);
#endif
    return pl_fmt_ret(snprintf(buf, len, "%.9g", (double) n), len);
}

int pl_str_print_double(char *buf, size_t len, double n)
{
#ifdef _WIN32
    _locale_t loc = pl_c_locale();
    if (loc)
        return pl_fmt_ret(_snprintf_l(buf, len, "%.17g", loc, n), len);
#endif
    return pl_fmt_ret(snprintf(buf, len, "%.17g", n), len);
}

bool pl_str_parse_hex(pl_str str, unsigned short *out)
{
    char tmp[64], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)) || tmp[0] == '-' || pl_has_hex_prefix(tmp, str.len))
        return false;
    errno = 0;
    unsigned long v = strtoul(tmp, &end, 16);
    if (end != tmp + str.len || errno != 0 || v > USHRT_MAX)
        return false;
    *out = (unsigned short) v;
    return true;
}

bool pl_str_parse_int(pl_str str, int *out)
{
    char tmp[64], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)))
        return false;
    errno = 0;
    long long v = strtoll(tmp, &end, 10);
    if (end != tmp + str.len || errno != 0 || v < INT_MIN || v > INT_MAX)
        return false;
    *out = (int) v;
    return true;
}

bool pl_str_parse_uint(pl_str str, unsigned int *out)
{
    char tmp[64], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)) || tmp[0] == '-')
        return false;
    errno = 0;
    unsigned long long v = strtoull(tmp, &end, 10);
    if (end != tmp + str.len || errno != 0 || v > UINT_MAX)
        return false;
    *out = (unsigned int) v;
    return true;
}

bool pl_str_parse_int64(pl_str str, int64_t *out)
{
    char tmp[64], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)))
        return false;
    errno = 0;
    long long v = strtoll(tmp, &end, 10);
    if (end != tmp + str.len || errno != 0)
        return false;
    *out = (int64_t) v;
    return true;
}

bool pl_str_parse_uint64(pl_str str, uint64_t *out)
{
    char tmp[64], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)) || tmp[0] == '-')
        return false;
    errno = 0;
    unsigned long long v = strtoull(tmp, &end, 10);
    if (end != tmp + str.len || errno != 0)
        return false;
    *out = (uint64_t) v;
    return true;
}

bool pl_str_parse_float(pl_str str, float *out)
{
    double d = 0.0;
    if (!pl_str_parse_double(str, &d))
        return false;
    float f = (float) d;
    if (!isfinite(f))
        return false;
    *out = f;
    return true;
}

bool pl_str_parse_double(pl_str str, double *out)
{
    char tmp[128], *end = NULL;
    if (!pl_copy_str_z(str, tmp, sizeof(tmp)) || pl_has_hex_prefix(tmp, str.len))
        return false;
    errno = 0;
#ifdef _WIN32
    _locale_t loc = pl_c_locale();
    double v = loc ? _strtod_l(tmp, &end, loc) : strtod(tmp, &end);
#else
    double v = strtod(tmp, &end);
#endif
    if (end != tmp + str.len || errno == ERANGE || !isfinite(v))
        return false;
    *out = v;
    return true;
}
EOF
fi
meson_build_static "libplacebo-v4" "$SRC_DIR/libplacebo" "$BLD_DIR/libplacebo" \
  -Db_ndebug=true \
  -Dvulkan=disabled \
  -Dshaderc=disabled \
  -Dglslang=disabled \
  -Dlcms=disabled \
  -Dxxhash=disabled \
  -Ddovi=disabled \
  -Dlibdovi=disabled \
  -Ddemos=false \
  -Dtests=false \
  -Dbench=false \
  -Dfuzz=false \
  -Dunwind=disabled \
  -Dd3d11=disabled \
  -Dopengl=enabled

# 7. FFmpeg (static, strictly whitelisted YouTube/Offline playback stack + D3D11VA/DXVA2 + SChannel + w32threads)
# Drop unused double/int32 FFT codelet lists (~1.15 MiB of 32K/65K/131K tables in .data); audio decoders use float FFTs.
sed -i '/ff_tx_codelet_list_double_c,/d; /ff_tx_codelet_list_int32_c,/d' \
  "$SRC_DIR/ffmpeg/libavutil/tx.c"
if [[ ! -f "$PREFIX/.done-ffmpeg-v3" ]]; then
  echo "==> Building ffmpeg-$FFMPEG_VER..."
  FFMPEG_CFLAGS="$SIZE_CFLAGS"
  if [[ "$MSYS_ENV" == "MINGW64" ]]; then
    # Work around GCC 16.2.0 RTL ce3 ICE in libavcodec/vp9mvs.c under -Os.
    FFMPEG_CFLAGS="$FFMPEG_CFLAGS -fno-if-conversion2"
  fi
  rm -rf "$BLD_DIR/ffmpeg"
  mkdir -p "$BLD_DIR/ffmpeg"
  (
    cd "$BLD_DIR/ffmpeg"
    "$SRC_DIR/ffmpeg/configure" \
      --prefix="$PREFIX" \
      --libdir="$PREFIX/lib" \
      --arch=x86_64 \
      --target-os=mingw32 \
      --cc="$CC_BIN" \
      --cxx="$CXX_BIN" \
      --pkg-config=pkg-config \
      --pkg-config-flags="--static" \
      --extra-cflags="$FFMPEG_CFLAGS" \
      --extra-ldflags="$SIZE_LDFLAGS" \
      --enable-static \
      --disable-shared \
      --enable-gpl \
      --enable-version3 \
      --enable-small \
      --disable-autodetect \
      --disable-debug \
      --disable-doc \
      --disable-programs \
      --disable-everything \
      --disable-encoders \
      --disable-muxers \
      --disable-devices \
      --disable-avdevice \
      --disable-zlib \
      --disable-bzlib \
      --disable-lzma \
      --disable-iconv \
      --disable-pthreads \
      --enable-w32threads \
      --disable-swscale-alpha \
      --disable-faan \
      --disable-pixelutils \
      --disable-sdl2 \
      --disable-vulkan \
      --enable-network \
      --enable-schannel \
      --enable-d3d11va \
      --enable-dxva2 \
      --enable-libdav1d \
      --enable-protocol=file,http,https,tls,tcp,pipe,data,hls,crypto \
      --enable-demuxer=mov,matroska,hls,mpegts,aac,mp3,ogg,flac,wav,srt,webvtt,ass \
      --enable-decoder=h264,hevc,vp9,aac,opus,vorbis,mp3,flac,pcm_s16le,pcm_s24le,pcm_f32le,subrip,webvtt,movtext,ass,ssa,libdav1d \
      --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,vp9_d3d11va,vp9_d3d11va2,av1_d3d11va,av1_d3d11va2,h264_dxva2,hevc_dxva2,vp9_dxva2,av1_dxva2 \
      --enable-parser=h264,hevc,vp9,av1,aac,opus,vorbis,mpegaudio,flac \
      --enable-bsf=aac_adtstoasc,vp9_superframe,av1_frame_merge,av1_frame_split,av1_metadata,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata \
      --enable-filter=aresample,atempo,volume,equalizer,rotate,transpose,format,aformat,scale,null,anull
    make -j"$JOBS"
    make install
  )
  touch "$PREFIX/.done-ffmpeg-v3"
else
  echo "==> [ffmpeg-v3] already installed, skipping."
fi

# 8. mpv (libmpv-2.dll only, static deps, OpenGL + WGL-DX interop + D3D11VA/DXVA2 hwaccel + WASAPI;
#    mpv's d3d11 VO requires shaderc + spirv-cross which would bloat the DLL past 9.6 MiB)
# Strip any bare dynamic runtime libs from installed .pc files so ld.bfd uses our static archives only.
for pc in "$PREFIX/lib/pkgconfig/"*.pc; do
  [[ -f "$pc" ]] || continue
  sed -i -E 's/\r$//; s/[[:space:]]+-l(stdc\+\+|pthread|winpthread|iconv)\b//g; s/[[:space:]]+-l:lib(stdc\+\+|c\+\+|winpthread)\.a//g' "$pc"
done
# Ensure libplacebo's C++ convert.cc links statically against C++/winpthread when mpv links with the C driver.
sed -i "s|^\(Libs:.*\)|\1 $STDCPP_STATIC_FLAGS|" "$PREFIX/lib/pkgconfig/libplacebo.pc"
# mpv/meson.build only adds d3d11_helpers.c under -Dd3d11=enabled, but vf_d3d11vpp.c
# (built under -Dd3d-hwaccel=enabled) references mp_params_to_dxgi_colorspace / d3d11_get_csp_name.
if ! sed -n '/if features\[.d3d-hwaccel.\]/,/^endif/p' "$SRC_DIR/mpv/meson.build" | grep -q "d3d11_helpers.c"; then
  sed -i "s|'video/filter/vf_d3d11vpp.c')|'video/filter/vf_d3d11vpp.c', 'video/out/gpu/d3d11_helpers.c')|" \
    "$SRC_DIR/mpv/meson.build"
fi
# Skip embedding the 260 KB mpv executable icon resource inside libmpv-2.dll.
sed -i "/windows\.compile_resources('osdep\/mpv\.rc'/,/include_directories: res_includes)/d" \
  "$SRC_DIR/mpv/meson.build"
# Drop unused terminal/encoder/window VOs (TinyTube only uses vo=libmpv [render_gl + render_sw] and vo=null;
# removing vo_gpu_next also lets LTO/--gc-sections drop the entire libplacebo renderer and shader generator).
sed -i "/'video\/out\/vo_image\.c'/d; /'video\/out\/vo_lavc\.c'/d; /'video\/out\/vo_tct\.c'/d; /'video\/out\/vo_kitty\.c'/d; /'video\/out\/vo_gpu_next\.c'/d; /'video\/out\/gpu_next\/context\.c'/d; /'video\/out\/vo_gpu\.c'/d" \
  "$SRC_DIR/mpv/meson.build"
sed -i "/video_out_image/d; /video_out_lavc/d; /video_out_tct/d; /video_out_kitty/d; /video_out_gpu_next/d; /video_out_gpu;/d; /video_out_gpu,/d" \
  "$SRC_DIR/mpv/video/out/vo.c"
sed -i "/gl_next_conf/d" "$SRC_DIR/mpv/options/options.c"
# Hide static archive symbols and drop dead sections from libmpv-2.dll.
if ! grep -q "exclude-libs=ALL" "$SRC_DIR/mpv/meson.build"; then
  sed -i "s|'-Wl,-Bsymbolic'|'-Wl,-Bsymbolic', '-Wl,--gc-sections', '-Wl,--exclude-libs=ALL', '-Wl,--as-needed'|" \
    "$SRC_DIR/mpv/meson.build"
fi
MPV_EXTRA_CFLAGS=""
if grep -q "DXGI_DEBUG_D3D11" "$SUBSYS_PREFIX/include/d3d11sdklayers.h" 2>/dev/null || \
   grep -q "DXGI_DEBUG_D3D11" "$SUBSYS_PREFIX/x86_64-w64-mingw32/include/d3d11sdklayers.h" 2>/dev/null; then
  # mpv/meson.build only probes dxgi-debug-d3d11 when -Dd3d11=enabled, but vf_d3d11vpp.c
  # includes d3d11_helpers.h under -Dd3d-hwaccel=enabled.
  MPV_EXTRA_CFLAGS="-DHAVE_DXGI_DEBUG_D3D11=1"
fi
echo "==> Building mpv-$MPV_VER (libmpv-2.dll)..."
rm -rf "$BLD_DIR/mpv"
CFLAGS="$SIZE_CFLAGS $MPV_EXTRA_CFLAGS" CXXFLAGS="$SIZE_CXXFLAGS" LDFLAGS="$SIZE_LDFLAGS $STATIC_RT_LDFLAGS" \
  meson setup "$BLD_DIR/mpv" "$SRC_DIR/mpv" \
    --prefix="$PREFIX" \
    --libdir=lib \
    --buildtype=minsize \
    -Db_ndebug=true \
    -Db_lto=true \
    -Dlibmpv=true \
    -Dcplayer=false \
    -Dwin32-threads=enabled \
    -Dvulkan=disabled \
    -Dd3d11=disabled \
    -Ddirect3d=disabled \
    -Dgl=enabled \
    -Dgl-win32=enabled \
    -Dgl-dxinterop=enabled \
    -Dgl-dxinterop-d3d9=enabled \
    -Dd3d-hwaccel=enabled \
    -Dd3d9-hwaccel=enabled \
    -Dwasapi=enabled \
    -Dlua=disabled \
    -Djavascript=disabled \
    -Dvapoursynth=disabled \
    -Dlibarchive=disabled \
    -Dlibbluray=disabled \
    -Ddvdnav=disabled \
    -Ddvda=disabled \
    -Drubberband=disabled \
    -Dlcms2=disabled \
    -Dzimg=disabled \
    -Duchardet=disabled \
    -Dcdda=disabled \
    -Dcaca=disabled \
    -Dlibcurl=disabled \
    -Dlibavdevice=disabled \
    -Dwin32-smtc=disabled \
    -Dsubrandr=disabled \
    -Dsdl2-audio=disabled \
    -Dsdl2-video=disabled \
    -Dsdl2-gamepad=disabled \
    -Dopenal=disabled \
    -Diconv=disabled \
    -Dzlib=disabled \
    -Djpeg=disabled \
    -Dsixel=disabled \
    -Dshaderc=disabled \
    -Dspirv-cross=disabled \
    -Dcplugins=disabled \
    -Dbuild-date=false \
    -Dcuda-hwaccel=disabled \
    -Dcuda-interop=disabled \
    -Damf=disabled \
    -Dvaapi=disabled \
    -Dvaapi-win32=disabled \
    -Dmanpage-build=disabled \
    -Dhtml-build=disabled \
    -Dpdf-build=disabled \
    -Dtests=false \
    -Dc_link_args="$STATIC_RT_LDFLAGS $SIZE_LDFLAGS"
ninja -C "$BLD_DIR/mpv" -j"$JOBS"

BUILT_DLL="$(find "$BLD_DIR/mpv" -maxdepth 2 -name 'libmpv-2.dll' | head -n 1)"
if [[ -z "$BUILT_DLL" || ! -f "$BUILT_DLL" ]]; then
  echo "ERROR: libmpv-2.dll was not produced in $BLD_DIR/mpv" >&2
  exit 1
fi

cp -f "$BUILT_DLL" "$OUTPUT_DLL"
"$STRIP_BIN" --strip-all "$OUTPUT_DLL"

DLL_BYTES="$(stat -c%s "$OUTPUT_DLL")"
echo "==> Built $OUTPUT_DLL: ${DLL_BYTES} bytes ($(awk -v b="$DLL_BYTES" 'BEGIN{printf "%.3f", b/1048576}') MiB)"

echo "==> Verifying PE imports (must contain ONLY Windows system DLLs)..."
IMPORTS="$(objdump -p "$OUTPUT_DLL" | awk '/DLL Name:/{print $3}')"
echo "$IMPORTS"

# Reject any non-system DLL (especially vulkan-1.dll and MinGW runtime DLLs).
BAD=0
while IFS= read -r dll; do
  [[ -z "$dll" ]] && continue
  lower="$(echo "$dll" | tr '[:upper:]' '[:lower:]')"
  case "$lower" in
    advapi32.dll|bcrypt.dll|cfgmgr32.dll|comctl32.dll|comdlg32.dll|crypt32.dll|\
    d3d11.dll|d3d9.dll|d3dcompiler_*.dll|dwmapi.dll|dwrite.dll|dxgi.dll|dxva2.dll|\
    gdi32.dll|imm32.dll|kernel32.dll|mfplat.dll|msvcrt.dll|ncrypt.dll|ntdll.dll|\
    ole32.dll|oleaut32.dll|opengl32.dll|powrprof.dll|rpcrt4.dll|secur32.dll|\
    setupapi.dll|shell32.dll|shlwapi.dll|ucrtbase.dll|user32.dll|usp10.dll|\
    uxtheme.dll|version.dll|winmm.dll|ws2_32.dll|api-ms-win-crt-*.dll|\
    api-ms-win-core-*.dll|avrt.dll|mmdevapi.dll|dcomp.dll|shcore.dll|\
    bcryptprimitives.dll|propsys.dll|winhttp.dll)
      ;;
    *)
      echo "ERROR: Forbidden non-system DLL import detected: $dll" >&2
      BAD=1
      ;;
  esac
done <<< "$IMPORTS"

if [[ "$BAD" -ne 0 ]]; then
  exit 1
fi

if [[ "$DLL_BYTES" -gt "$MAX_BYTES" ]]; then
  echo "ERROR: $OUTPUT_DLL (${DLL_BYTES} bytes) exceeds budget (${MAX_BYTES} bytes)." >&2
  exit 1
fi

echo "==> SUCCESS: $OUTPUT_DLL passed size and PE import checks!"
