#!/usr/bin/env bash
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
export PIP_DISABLE_PIP_VERSION_CHECK=1
export CARGO_TERM_COLOR=always

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOCAL_BIN="$HOME/.local/bin"
CARGO_BIN="${CARGO_HOME:-$HOME/.cargo}/bin"

mkdir -p "$LOCAL_BIN" "$CARGO_BIN"
if [[ -d /opt/cargo/bin && -z "${CARGO_HOME:-}" ]]; then
  export CARGO_HOME="/opt/cargo"
  export RUSTUP_HOME="${RUSTUP_HOME:-/opt/rustup}"
  CARGO_BIN="$CARGO_HOME/bin"
elif [[ -d /usr/local/cargo/bin && -z "${CARGO_HOME:-}" ]]; then
  export CARGO_HOME="/usr/local/cargo"
  export RUSTUP_HOME="${RUSTUP_HOME:-/usr/local/rustup}"
  CARGO_BIN="$CARGO_HOME/bin"
fi
export PATH="$LOCAL_BIN:$CARGO_BIN:$PATH"

configure_bashrc() {
  local bashrc="$HOME/.bashrc"
  touch "$bashrc"
  # Allow non-interactive BASH_ENV shells to load PATH updates.
  sed -i '/case \$- in/,/esac/d' "$bashrc" 2>/dev/null || true

  # shellcheck disable=SC2016
  local opt_cargo_line='[[ -d /opt/cargo/bin ]] && export CARGO_HOME="${CARGO_HOME:-/opt/cargo}" RUSTUP_HOME="${RUSTUP_HOME:-/opt/rustup}"'
  # shellcheck disable=SC2016
  local local_cargo_line='[[ -d /usr/local/cargo/bin ]] && export CARGO_HOME="${CARGO_HOME:-/usr/local/cargo}" RUSTUP_HOME="${RUSTUP_HOME:-/usr/local/rustup}"'
  # shellcheck disable=SC2016
  local path_line='export PATH="$HOME/.local/bin:${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"'

  local line
  for line in "$opt_cargo_line" "$local_cargo_line" "$path_line"; do
    grep -qxF "$line" "$bashrc" || printf '%s\n' "$line" >> "$bashrc"
  done
}

install_missing_apt_packages() {
  local -a missing_pkgs=()

  command -v git >/dev/null 2>&1 || missing_pkgs+=(git)
  if ! command -v curl >/dev/null 2>&1; then
    missing_pkgs+=(curl ca-certificates)
  fi
  command -v cc >/dev/null 2>&1 || missing_pkgs+=(build-essential)
  command -v pkg-config >/dev/null 2>&1 || missing_pkgs+=(pkg-config)
  command -v jq >/dev/null 2>&1 || missing_pkgs+=(jq)
  command -v rg >/dev/null 2>&1 || missing_pkgs+=(ripgrep)
  command -v shellcheck >/dev/null 2>&1 || missing_pkgs+=(shellcheck)
  command -v pre-commit >/dev/null 2>&1 || missing_pkgs+=(pre-commit)

  if ! command -v python3 >/dev/null 2>&1; then
    missing_pkgs+=(python3 python3-pip python3-venv)
  elif ! python3 -c "import venv, ensurepip" >/dev/null 2>&1; then
    missing_pkgs+=(python3-pip python3-venv)
  fi

  if [[ "${#missing_pkgs[@]}" -gt 0 ]] && command -v apt-get >/dev/null 2>&1; then
    echo "Installing missing system packages: ${missing_pkgs[*]}"
    if [[ "$(id -u)" -eq 0 ]]; then
      apt-get update -qq
      apt-get install -y --no-install-recommends "${missing_pkgs[@]}"
    elif command -v sudo >/dev/null 2>&1; then
      sudo DEBIAN_FRONTEND=noninteractive apt-get update -qq
      sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${missing_pkgs[@]}"
    else
      echo "Error: cannot install missing apt packages (${missing_pkgs[*]}) without root or sudo" >&2
      exit 1
    fi
  fi
}

ensure_rust_toolchain() {
  if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
    echo "Error: cargo/rustc not found on PATH ($PATH)" >&2
    exit 1
  fi

  if command -v rustup >/dev/null 2>&1; then
    local rustc_ver rustc_major rustc_rest rustc_minor
    rustc_ver="$(rustc --version | awk '{print $2}')"
    rustc_major="${rustc_ver%%.*}"
    rustc_rest="${rustc_ver#*.}"
    rustc_minor="${rustc_rest%%.*}"

    if [[ "$rustc_major" -lt 1 || ( "$rustc_major" -eq 1 && "$rustc_minor" -lt 88 ) ]]; then
      echo "Upgrading Rust toolchain (found $rustc_ver, require >= 1.88)..."
      rustup toolchain install stable --profile default
      rustup default stable
    fi

    if ! cargo fmt --version >/dev/null 2>&1; then
      rustup component add rustfmt
    fi
    if ! cargo clippy --version >/dev/null 2>&1; then
      rustup component add clippy
    fi
  fi
}

install_cargo_deny() {
  local version="0.22.3"
  if command -v cargo-deny >/dev/null 2>&1; then
    return 0
  fi

  local os arch target sha256
  os="$(uname -s)"
  arch="$(uname -m)"

  case "${os}/${arch}" in
    Linux/x86_64)
      target="x86_64-unknown-linux-musl"
      sha256="f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c"
      ;;
    Linux/aarch64 | Linux/arm64)
      target="aarch64-unknown-linux-musl"
      sha256="7058ed596d0c395c793f8b9da2a5f9c1701bcf80988bead0e3774b30fc15b68d"
      ;;
    Darwin/arm64)
      target="aarch64-apple-darwin"
      sha256="be9bf38764d7b87998a27cd1897e507161bd6ac18fca12609cb292b6853ba4c9"
      ;;
    *)
      echo "Installing cargo-deny@${version} from crates.io..."
      cargo install --locked "cargo-deny@${version}"
      return 0
      ;;
  esac

  local tmpdir url archive
  tmpdir="$(mktemp -d)"
  url="https://github.com/EmbarkStudios/cargo-deny/releases/download/${version}/cargo-deny-${version}-${target}.tar.gz"
  archive="${tmpdir}/cargo-deny.tar.gz"

  echo "Installing cargo-deny ${version} (${target})..."
  if ! curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL "$url" -o "$archive"; then
    rm -rf "$tmpdir"
    exit 1
  fi

  if command -v sha256sum >/dev/null 2>&1; then
    if ! printf '%s  %s\n' "$sha256" "$archive" | sha256sum -c - >/dev/null; then
      rm -rf "$tmpdir"
      exit 1
    fi
  elif command -v shasum >/dev/null 2>&1; then
    if ! printf '%s  %s\n' "$sha256" "$archive" | shasum -a 256 -c - >/dev/null; then
      rm -rf "$tmpdir"
      exit 1
    fi
  else
    echo "Error: neither sha256sum nor shasum is available to verify cargo-deny" >&2
    rm -rf "$tmpdir"
    exit 1
  fi

  tar -xzf "$archive" -C "$tmpdir"
  install -m 0755 "${tmpdir}/cargo-deny-${version}-${target}/cargo-deny" "$LOCAL_BIN/cargo-deny"
  rm -rf "$tmpdir"
}

install_maturin() {
  local current_ver=""
  if command -v maturin >/dev/null 2>&1; then
    current_ver="$(maturin --version 2>/dev/null | awk '{print $2}' || true)"
  fi

  if [[ "$current_ver" == "1.16.0" ]]; then
    return 0
  fi

  local maturin_venv="$HOME/.local/share/adrkit-tools/maturin-venv"
  echo "Installing hash-verified maturin==1.16.0 into $maturin_venv..."
  rm -rf "$maturin_venv"
  mkdir -p "$(dirname "$maturin_venv")"
  python3 -m venv "$maturin_venv"
  "$maturin_venv/bin/python" -m pip install \
    --quiet \
    --disable-pip-version-check \
    --no-cache-dir \
    --only-binary :all: \
    --require-hashes \
    --no-deps \
    -r "$REPO_ROOT/.github/requirements-ci.txt"
  ln -sfn "$maturin_venv/bin/maturin" "$LOCAL_BIN/maturin"
}

warm_workspace_and_shims() {
  echo "Warming Cargo dependencies and installing adrkit CLI shims..."
  (
    cd "$REPO_ROOT"
    cargo fetch --locked
    cargo build --locked -p adrkit-cli
  )

  local bin_name
  for bin_name in adr pyadr git-adr; do
    install -m 0755 "$REPO_ROOT/target/debug/$bin_name" "$LOCAL_BIN/$bin_name"
  done

  "$LOCAL_BIN/adr" --repo-root "$REPO_ROOT" capabilities --json >/dev/null
}

configure_bashrc
install_missing_apt_packages
ensure_rust_toolchain
install_cargo_deny
install_maturin
warm_workspace_and_shims

echo "adrkit environment setup complete."
