#!/usr/bin/env bash
# Build & package TinyTube on Linux with automatic dependency checks.
#
# Usage:
#   ./tools/build-linux.sh [OPTIONS]
#
# Options:
#   --release           Build release binary (default)
#   --min-size          Build minimal-size binary using `--profile release-min`,
#                       pinned nightly (`tools/rust-nightly-toolchain.txt`),
#                       `-Z build-std=std,panic_abort`, `--target`, and `--locked`
#   --target <TRIPLE>   Explicit Rust target triple (defaults to host triple)
#   --debug             Build debug binary
#   --no-voice-search   Build with --no-default-features (omits tinyasr / cpal / ALSA)
#   --test              Run `cargo test` after building
#   --package           Create dist/TinyTube-<ver>-linux-<arch>.7z (falls back to .tar.gz if 7z missing)
#   --check-only        Only check dependencies without compiling
#   --locked            Pass --locked to cargo commands (default: enabled)
#   --unlocked          Allow updating Cargo.lock (ignored when --min-size is set)
#   -h, --help          Show this help message

set -euo pipefail

MIN_RUST_MAJOR=1
MIN_RUST_MINOR=92

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
PINNED_NIGHTLY="$(tr -d '[:space:]' < "$SCRIPT_DIR/rust-nightly-toolchain.txt")"

PROFILE="release"
MIN_SIZE=0
TARGET=""
NO_VOICE_SEARCH=0
RUN_TESTS=0
DO_PACKAGE=0
CHECK_ONLY=0
LOCKED=1

while [[ $# -gt 0 ]]; do
  case "$1" in
    --release) PROFILE="release"; MIN_SIZE=0 ;;
    --min-size) PROFILE="release-min"; MIN_SIZE=1; LOCKED=1 ;;
    --target)
      shift
      [[ $# -gt 0 ]] || { echo "Missing value for --target" >&2; exit 1; }
      TARGET="$1"
      ;;
    --debug) PROFILE="debug"; MIN_SIZE=0 ;;
    --no-voice-search) NO_VOICE_SEARCH=1 ;;
    --test) RUN_TESTS=1 ;;
    --package) DO_PACKAGE=1 ;;
    --check-only) CHECK_ONLY=1 ;;
    --locked) LOCKED=1 ;;
    --unlocked) [[ "$MIN_SIZE" -eq 0 ]] && LOCKED=0 ;;
    -h|--help)
      sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $1 (use --help for usage)" >&2
      exit 1
      ;;
  esac
  shift
done

if [[ -t 1 ]]; then
  C_RESET=$'\033[0m'
  C_CYAN=$'\033[36m'
  C_GREEN=$'\033[32m'
  C_YELLOW=$'\033[33m'
  C_RED=$'\033[31m'
  C_GRAY=$'\033[90m'
else
  C_RESET="" C_CYAN="" C_GREEN="" C_YELLOW="" C_RED="" C_GRAY=""
fi

MISSING_REQUIRED=()
MISSING_PKGS_DEB=()
MISSING_PKGS_FEDORA=()
MISSING_PKGS_ARCH=()
MISSING_PKGS_SUSE=()

header() {
  printf "\n%s=== %s ===%s\n" "$C_CYAN" "$1" "$C_RESET"
}

ok() {
  printf "  %s[OK]%s      %-24s %s\n" "$C_GREEN" "$C_RESET" "$1" "$2"
}

warn() {
  printf "  %s[WARN]%s    %-24s %s\n" "$C_YELLOW" "$C_RESET" "$1" "$2"
}

info() {
  printf "  %s[INFO]%s    %-24s %s\n" "$C_GRAY" "$C_RESET" "$1" "$2"
}

miss() {
  printf "  %s[MISSING]%s %-24s %s\n" "$C_RED" "$C_RESET" "$1" "$2"
  MISSING_REQUIRED+=("$1")
}

add_pkg() {
  local deb="$1" fed="$2" arch="$3" suse="$4"
  [[ -n "$deb" ]]  && MISSING_PKGS_DEB+=("$deb")
  [[ -n "$fed" ]]  && MISSING_PKGS_FEDORA+=("$fed")
  [[ -n "$arch" ]] && MISSING_PKGS_ARCH+=("$arch")
  [[ -n "$suse" ]] && MISSING_PKGS_SUSE+=("$suse")
}

detect_distro() {
  if [[ -r /etc/os-release ]]; then
    # shellcheck disable=SC1091
    source /etc/os-release
    local ids="${ID:-} ${ID_LIKE:-}"
    if [[ "$ids" =~ (ubuntu|debian|pop|mint|elementary|kali) ]]; then
      echo "debian"
    elif [[ "$ids" =~ (fedora|rhel|centos|rocky|almalinux) ]]; then
      echo "fedora"
    elif [[ "$ids" =~ (arch|manjaro|endeavouros|cachyos) ]]; then
      echo "arch"
    elif [[ "$ids" =~ (opensuse|suse) ]]; then
      echo "suse"
    else
      echo "unknown"
    fi
  else
    echo "unknown"
  fi
}

check_rust() {
  if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1; then
    miss "Rust / Cargo" "rustc or cargo not found (install from https://rustup.rs/)"
    return
  fi

  local ver_str
  ver_str="$(rustc --version)"
  if [[ "$ver_str" =~ rustc[[:space:]]+([0-9]+)\.([0-9]+)\.([0-9]+) ]]; then
    local maj="${BASH_REMATCH[1]}"
    local min="${BASH_REMATCH[2]}"
    local pat="${BASH_REMATCH[3]}"
    if (( maj > MIN_RUST_MAJOR || (maj == MIN_RUST_MAJOR && min >= MIN_RUST_MINOR) )); then
      ok "Rust toolchain" "rustc ${maj}.${min}.${pat} (requires >= ${MIN_RUST_MAJOR}.${MIN_RUST_MINOR})"
    else
      miss "Rust toolchain" "rustc ${maj}.${min}.${pat} is older than ${MIN_RUST_MAJOR}.${MIN_RUST_MINOR}+ (run: rustup update stable)"
    fi
  else
    warn "Rust toolchain" "Could not parse version: $ver_str"
  fi

  ok "Cargo" "$(cargo --version)"

  if [[ "$MIN_SIZE" -eq 1 ]]; then
    if ! command -v rustup >/dev/null 2>&1; then
      miss "rustup" "required for pinned nightly '$PINNED_NIGHTLY' (-Z build-std)"
      return
    fi
    if rustup toolchain list | grep -Fq "$PINNED_NIGHTLY"; then
      ok "Pinned nightly" "$PINNED_NIGHTLY ($(rustc "+$PINNED_NIGHTLY" --version))"
    else
      miss "Pinned nightly" "toolchain '$PINNED_NIGHTLY' not installed (run: rustup toolchain install $PINNED_NIGHTLY --component rust-src)"
      return
    fi
    if rustup component list --toolchain "$PINNED_NIGHTLY" --installed | grep -Eq '^rust-src'; then
      ok "rust-src" "installed for $PINNED_NIGHTLY"
    else
      miss "rust-src" "missing for $PINNED_NIGHTLY (run: rustup component add rust-src --toolchain $PINNED_NIGHTLY)"
    fi
  fi
}

check_cmd() {
  local label="$1" cmd="$2" deb="$3" fed="$4" arch="$5" suse="$6"
  if command -v "$cmd" >/dev/null 2>&1; then
    ok "$label" "$(command -v "$cmd")"
  else
    miss "$label" "'$cmd' not found in PATH"
    add_pkg "$deb" "$fed" "$arch" "$suse"
  fi
}

check_pkg_config() {
  local pc="$1" deb="$2" fed="$3" arch="$4" suse="$5"
  if ! command -v pkg-config >/dev/null 2>&1; then
    return
  fi
  if pkg-config --exists "$pc" 2>/dev/null; then
    local ver
    ver="$(pkg-config --modversion "$pc" 2>/dev/null || true)"
    ok "lib: $pc" "${ver:-found}"
  else
    miss "lib: $pc" "pkg-config module '$pc' not found"
    add_pkg "$deb" "$fed" "$arch" "$suse"
  fi
}

check_build_deps() {
  # Core C/C++ build tools
  if command -v cc >/dev/null 2>&1 || command -v gcc >/dev/null 2>&1; then
    ok "C compiler" "$(command -v cc || command -v gcc)"
  else
    miss "C compiler" "gcc/cc not found"
    add_pkg "build-essential" "gcc gcc-c++ make" "base-devel" "gcc gcc-c++ make"
  fi
  check_cmd "pkg-config" "pkg-config" "pkg-config" "pkgconf-pkg-config" "pkgconf" "pkg-config"
  check_cmd "cmake"      "cmake"      "cmake"      "cmake"              "cmake"   "cmake"
  check_cmd "clang"      "clang"      "clang"      "clang"              "clang"   "clang"

  # Required development libraries (mirrors .github/workflows/linux.yml)
  check_pkg_config "fontconfig"     "libfontconfig1-dev"     "fontconfig-devel"        "fontconfig"    "fontconfig-devel"
  check_pkg_config "freetype2"      "libfreetype-dev"        "freetype-devel"          "freetype2"     "freetype2-devel"
  check_pkg_config "wayland-client" "libwayland-dev"         "wayland-devel"           "wayland"       "wayland-devel"
  check_pkg_config "xkbcommon"      "libxkbcommon-dev"       "libxkbcommon-devel"      "libxkbcommon"  "libxkbcommon-devel"
  check_pkg_config "xkbcommon-x11"  "libxkbcommon-x11-dev"   "libxkbcommon-x11-devel"  "libxkbcommon-x11" "libxkbcommon-x11-devel"
  check_pkg_config "x11"            "libx11-dev"             "libX11-devel"            "libx11"        "libX11-devel"
  check_pkg_config "x11-xcb"        "libx11-xcb-dev"         "libX11-devel"            "libx11"        "libX11-devel"
  check_pkg_config "xcb"            "libxcb1-dev"            "libxcb-devel"            "libxcb"        "libxcb-devel"
  check_pkg_config "xcb-xkb"        "libxcb-xkb-dev"         "libxcb-devel"            "libxcb"        "libxcb-devel"
  check_pkg_config "vulkan"         "libvulkan-dev"          "vulkan-loader-devel"     "vulkan-icd-loader" "vulkan-devel"
  check_pkg_config "openssl"        "libssl-dev"             "openssl-devel"           "openssl"       "libopenssl-devel"
  check_pkg_config "sqlite3"        "libsqlite3-dev"         "sqlite-devel"            "sqlite"        "sqlite3-devel"
  check_pkg_config "libzstd"        "libzstd-dev"            "libzstd-devel"           "zstd"          "libzstd-devel"

  if [[ "$NO_VOICE_SEARCH" -eq 0 ]]; then
    check_pkg_config "alsa" "libasound2-dev" "alsa-lib-devel" "alsa-lib" "alsa-devel"
  fi
}

check_runtime_deps() {
  if ldconfig -p 2>/dev/null | grep -Eq 'libmpv\.so\.(2|1)'; then
    local mpv_lib
    mpv_lib="$(ldconfig -p 2>/dev/null | grep -Em1 'libmpv\.so\.(2|1)' | awk '{print $NF}')"
    ok "libmpv (runtime)" "$mpv_lib"
  elif pkg-config --exists mpv 2>/dev/null; then
    ok "libmpv (runtime)" "pkg-config mpv $(pkg-config --modversion mpv)"
  else
    warn "libmpv (runtime)" "Not installed (required to play video: apt install libmpv2 | dnf install mpv-libs | pacman -S mpv)"
  fi

  if [[ "$DO_PACKAGE" -eq 1 ]]; then
    if command -v 7z >/dev/null 2>&1 || command -v 7zz >/dev/null 2>&1; then
      local zcmd
      zcmd="$(command -v 7z || command -v 7zz)"
      ok "7-Zip (packaging)" "$zcmd"
    else
      warn "7-Zip (packaging)" "Not found — will fall back to .tar.gz (install p7zip-full / 7zip)"
    fi
  fi

  for tool in yt-dlp ffmpeg deno; do
    if command -v "$tool" >/dev/null 2>&1; then
      ok "$tool (runtime)" "$(command -v "$tool")"
    else
      info "$tool (runtime)" "Not in PATH (optional; TinyTube can fetch yt-dlp/ffmpeg or fall back to QuickJS)"
    fi
  done
}

print_install_hint() {
  local distro
  distro="$(detect_distro)"
  echo ""
  echo "Suggested install command for missing system packages:"
  case "$distro" in
    debian)
      if (( ${#MISSING_PKGS_DEB[@]} > 0 )); then
        local uniq
        uniq="$(printf '%s\n' "${MISSING_PKGS_DEB[@]}" | awk '!seen[$0]++' | tr '\n' ' ')"
        echo "  sudo apt-get update && sudo apt-get install -y ${uniq}"
      fi
      ;;
    fedora)
      if (( ${#MISSING_PKGS_FEDORA[@]} > 0 )); then
        local uniq
        uniq="$(printf '%s\n' "${MISSING_PKGS_FEDORA[@]}" | awk '!seen[$0]++' | tr '\n' ' ')"
        echo "  sudo dnf install -y ${uniq}"
      fi
      ;;
    arch)
      if (( ${#MISSING_PKGS_ARCH[@]} > 0 )); then
        local uniq
        uniq="$(printf '%s\n' "${MISSING_PKGS_ARCH[@]}" | awk '!seen[$0]++' | tr '\n' ' ')"
        echo "  sudo pacman -S --needed ${uniq}"
      fi
      ;;
    suse)
      if (( ${#MISSING_PKGS_SUSE[@]} > 0 )); then
        local uniq
        uniq="$(printf '%s\n' "${MISSING_PKGS_SUSE[@]}" | awk '!seen[$0]++' | tr '\n' ' ')"
        echo "  sudo zypper install -y ${uniq}"
      fi
      ;;
    *)
      echo "  Debian/Ubuntu: sudo apt-get install -y build-essential pkg-config cmake clang libfontconfig1-dev libfreetype-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libx11-xcb-dev libxcb1-dev libxcb-xkb-dev libvulkan-dev libssl-dev libsqlite3-dev libzstd-dev libasound2-dev libmpv2"
      echo "  Fedora:        sudo dnf install -y gcc gcc-c++ make pkgconf-pkg-config cmake clang fontconfig-devel freetype-devel wayland-devel libxkbcommon-devel libxkbcommon-x11-devel libX11-devel libxcb-devel vulkan-loader-devel openssl-devel sqlite-devel libzstd-devel alsa-lib-devel mpv-libs"
      echo "  Arch:          sudo pacman -S --needed base-devel pkgconf cmake clang fontconfig freetype2 wayland libxkbcommon libxkbcommon-x11 libx11 libxcb vulkan-icd-loader openssl sqlite zstd alsa-lib mpv"
      ;;
  esac
}

package_linux() {
  local version="$1"
  local bin_path="$2"
  local arch
  arch="$(uname -m)"
  local dist_dir="$REPO_ROOT/dist"
  local pkg_name="TinyTube-${version}-linux-${arch}"
  local stage_dir="$dist_dir/$pkg_name"

  header "Packaging TinyTube $version (Linux $arch)"
  rm -rf "$stage_dir" "$dist_dir/${pkg_name}.7z" "$dist_dir/${pkg_name}.tar.gz"
  mkdir -p "$stage_dir"

  cp "$bin_path" "$stage_dir/tinytube"
  if [[ "$PROFILE" == "release" || "$PROFILE" == "release-min" ]] && command -v strip >/dev/null 2>&1; then
    strip "$stage_dir/tinytube" || true
  fi
  cp "$REPO_ROOT/packaging/linux/tinytube.desktop" "$REPO_ROOT/packaging/linux/install.sh" "$stage_dir/"
  chmod +x "$stage_dir/install.sh" "$stage_dir/tinytube"
  cp "$REPO_ROOT/assets/logo.png" "$stage_dir/tinytube.png"
  cp "$REPO_ROOT/LICENSE" "$REPO_ROOT/README.md" "$stage_dir/"
  for lic in tinyasr-LICENSE.txt THIRD_PARTY_LICENSES.md UPSTREAM-MIT-LICENSE.txt; do
    if [[ -f "$REPO_ROOT/assets/licenses/$lic" ]]; then
      cp "$REPO_ROOT/assets/licenses/$lic" "$stage_dir/"
    fi
  done

  if command -v 7z >/dev/null 2>&1 || command -v 7zz >/dev/null 2>&1; then
    local zcmd
    zcmd="$(command -v 7z || command -v 7zz)"
    (cd "$dist_dir" && "$zcmd" a -t7z -m0=lzma2 -mx=9 -mfb=64 -md=64m -ms=on "${pkg_name}.7z" "$pkg_name" >/dev/null)
    rm -rf "$stage_dir"
    local size_h
    size_h="$(du -h "$dist_dir/${pkg_name}.7z" | awk '{print $1}')"
    ok "7z Archive" "$dist_dir/${pkg_name}.7z ($size_h)"
  else
    tar -C "$dist_dir" -czf "$dist_dir/${pkg_name}.tar.gz" "$pkg_name"
    rm -rf "$stage_dir"
    local size_h
    size_h="$(du -h "$dist_dir/${pkg_name}.tar.gz" | awk '{print $1}')"
    ok "Tarball (fallback)" "$dist_dir/${pkg_name}.tar.gz ($size_h)"
  fi
}

# ── Main ─────────────────────────────────────────────────────────────────────
cd "$REPO_ROOT"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
echo "TinyTube v${VERSION} — Linux Build Script"

header "Checking Dependencies"
check_rust
check_build_deps
check_runtime_deps

if (( ${#MISSING_REQUIRED[@]} > 0 )); then
  printf "\n%sDependency check FAILED. Missing required items:%s %s\n" \
    "$C_RED" "$C_RESET" "${MISSING_REQUIRED[*]}"
  print_install_hint
  exit 1
fi

printf "\n%sAll required dependencies are satisfied.%s\n" "$C_GREEN" "$C_RESET"
if [[ "$CHECK_ONLY" -eq 1 ]]; then
  exit 0
fi

if [[ -z "$TARGET" && "$MIN_SIZE" -eq 1 ]]; then
  TARGET="$(rustc "+$PINNED_NIGHTLY" -vV | awk '/^host:/ { print $2 }')"
fi

header "Building TinyTube ($PROFILE${TARGET:+, $TARGET})"
CARGO_CMD=(cargo)
CARGO_ARGS=(build)
if [[ "$MIN_SIZE" -eq 1 ]]; then
  CARGO_CMD=(cargo "+$PINNED_NIGHTLY")
  CARGO_ARGS+=(
    --profile release-min
    --target "$TARGET"
    --locked
    -Z build-std=std,panic_abort
    -Z build-std-features=optimize_for_size
  )
else
  [[ "$PROFILE" == "release" ]] && CARGO_ARGS+=(--release)
  [[ -n "$TARGET" ]] && CARGO_ARGS+=(--target "$TARGET")
  [[ "$LOCKED" -eq 1 ]] && CARGO_ARGS+=(--locked)
fi
[[ "$NO_VOICE_SEARCH" -eq 1 ]] && CARGO_ARGS+=(--no-default-features)

START_TS="$(date +%s)"
if [[ "$MIN_SIZE" -eq 1 ]]; then
  MIN_RUSTFLAGS="-Zunstable-options -C panic=immediate-abort -Zlocation-detail=none"
  [[ -n "${RUSTFLAGS:-}" ]] && MIN_RUSTFLAGS="${RUSTFLAGS} ${MIN_RUSTFLAGS}"
  echo "  Running: RUSTFLAGS=\"$MIN_RUSTFLAGS\" ${CARGO_CMD[*]} ${CARGO_ARGS[*]}"
  RUSTFLAGS="$MIN_RUSTFLAGS" "${CARGO_CMD[@]}" "${CARGO_ARGS[@]}"
else
  echo "  Running: ${CARGO_CMD[*]} ${CARGO_ARGS[*]}"
  "${CARGO_CMD[@]}" "${CARGO_ARGS[@]}"
fi
END_TS="$(date +%s)"

if [[ -n "$TARGET" ]]; then
  OUT_BIN="$REPO_ROOT/target/$TARGET/$PROFILE/tinytube"
else
  OUT_BIN="$REPO_ROOT/target/$PROFILE/tinytube"
fi
BIN_SIZE="$(du -h "$OUT_BIN" | awk '{print $1}')"
ok "Built binary" "$OUT_BIN ($BIN_SIZE, $((END_TS - START_TS))s)"

if [[ "$RUN_TESTS" -eq 1 ]]; then
  header "Running Tests"
  TEST_ARGS=(test)
  [[ "$PROFILE" == "release" || "$PROFILE" == "release-min" ]] && TEST_ARGS+=(--release)
  [[ -n "$TARGET" ]] && TEST_ARGS+=(--target "$TARGET")
  [[ "$NO_VOICE_SEARCH" -eq 1 ]] && TEST_ARGS+=(--no-default-features)
  [[ "$LOCKED" -eq 1 ]] && TEST_ARGS+=(--locked)
  echo "  Running: cargo ${TEST_ARGS[*]}"
  cargo "${TEST_ARGS[@]}"
fi

if [[ "$DO_PACKAGE" -eq 1 ]]; then
  package_linux "$VERSION" "$OUT_BIN"
fi

printf "\n%sBuild completed successfully!%s\n" "$C_GREEN" "$C_RESET"
