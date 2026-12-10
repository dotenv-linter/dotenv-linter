#!/bin/sh

set -e

DOTENV_LINTER="dotenv-linter"
DOTENV_LINTER_REPO="${DOTENV_LINTER}/${DOTENV_LINTER}"
DOTENV_LINTER_GITHUB="https://github.com/${DOTENV_LINTER_REPO}"
DOTENV_LINTER_RELEASES="${DOTENV_LINTER_GITHUB}/releases"

usage() {
    require_cmd cat
    this=$1
    cat 1>&2 <<EOF
$this: download binaries for dotenv-linter

USAGE:
    $this [FLAGS] [OPTIONS] <tag>

FLAGS:
    -h, --help      Prints help information

OPTIONS:
    -b, --bindir <DIR_PATH>     Sets bindir or installation directory. Defaults to ./bin

ARGS:
    <tag>       is a tag from ${DOTENV_LINTER_RELEASES}. If tag is missing, then the latest will be used.
EOF
    exit 2
}

parse_args() {
  BINDIR=${BINDIR:-./bin}
  while [ "$#" -gt 0 ]; do
    case $1 in
        -h|--help)
            usage "$0"
            # shellcheck disable=SC2317
            shift # past argument
            ;;
        -b|--bindir)
            BINDIR="$2"
            shift # past argument
            shift # past value
            ;;
        *) TAG=$1
            shift # past argument
            ;;
    esac
  done
}

# Returns 0 if $1 is a valid semantic version. For example 1.0.0
check_semver() {
    echo "$1" | grep -E '^[0-9]+\.[0-9]+\.[0-9]+$' > /dev/null
}

# Returns 0 if $1 is a valid semantic version prefixed by v. For example v1.0.0
# Otherwise it calls err
check_tag() {
    if echo "$1" | grep -E "^v.+$" > /dev/null; then
        version=$(printf '%s' "$1" | cut -c 2-)
        if check_semver "$version"; then
            return 0;
        fi
    fi
    err "Invalid tag '$1': tag must be 'v' followed by a valid semantic version, like 'v3.2.0'"
}

main() {
    parse_args "$@"

    require_cmd uname
    require_cmd mktemp
    require_cmd grep
    require_cmd rm

    get_architecture || return 1
    _arch="$RETVAL"

    case $_arch in
        win-*) _ext=".zip" ;;
        *) _ext=".tar.gz" ;;
    esac

    _archive_name="${DOTENV_LINTER}-${_arch}${_ext}"

    if [ -z "${TAG}" ]; then
        println "The latest version will be installed."
        _url="${DOTENV_LINTER_RELEASES}/latest/download/${_archive_name}"
    else
        check_tag "${TAG}"
        println "Version ${TAG} will be installed"
        _url="${DOTENV_LINTER_RELEASES}/download/${TAG}/${_archive_name}"
    fi

    # Installation
    _temp_dir=$(mktemp -d)
    _archive_path="${_temp_dir}/${_archive_name}"

    download "${_url}" "${_archive_path}" || return 1
    verify_release_checksum "${_archive_path}" "${_archive_name}" || return 1

    case $_archive_path in
        *.zip)
            extract_zip "${_archive_path}" "${_temp_dir}"
            _file_name="${DOTENV_LINTER}.exe"
        ;;
        *)  require_cmd tar
            tar -xzf "${_archive_path}" -C "${_temp_dir}"
            _file_name="${DOTENV_LINTER}"
        ;;
    esac

    test ! -d "${BINDIR}" && install -d "${BINDIR}"

    install "${_temp_dir}/${_file_name}" "${BINDIR}/" || err "Failed to install"
    _exe_path=${BINDIR}/${_file_name}

    println "Successfully installed $($_exe_path --version) to ${_exe_path}"

    rm -rf "${_temp_dir}"

    return 0;
}

get_architecture() {
    _ostype="$(uname -s)"
    _cputype="$(uname -m)"
    _clibtype="gnu"

    if [ "$_cputype" != "x86_64" ] && [ "$_cputype" != "aarch64" ] && [ "$_cputype" != "arm64" ]; then
	    err "Error: Unsupported architecture $_cputype. Only 'x86_64' and 'aarch64/arm64' binaries are available."
    fi

    if [ "$_ostype" = "Linux" ]; then
        if ldd --version 2>&1 | grep -q 'musl'; then
            _clibtype="musl"
        fi
    fi

    case "$_ostype" in

        Linux)
            if [ "$_clibtype" != "musl" ]; then
                _ostype=linux
            else
                # For 'musl' architecture we release alpine version
                _ostype=alpine
            fi
        ;;

        Darwin)
            _ostype=darwin
        ;;

        CYGWIN*|MINGW32*|MSYS*|MINGW*) # windows systems
            _ostype=win
            if [ "$_cputype" = "x86_64" ]; then
                _cputype="x64"
            fi
        ;;

        *)
            err "Unsupported OS type: $_ostype"
        ;;

    esac

    RETVAL="${_ostype}-${_cputype}"
}

# $1 - url for download. $2 - path to download
# Wrapper function for curl/wget
download() {
    if [ ! $# -eq 2 ]; then
        err "URL or target path not specified"
    fi

    if ! try_download "$1" "$2" || [ ! -f "$2" ]; then
        err "Failed to download file $1"
    fi
}

try_download() {
    if [ ! $# -eq 2 ]; then
        err "URL or target path not specified"
    fi

    if cmd_exists curl; then
        curl -sSfL "$1" -o "$2"
    elif cmd_exists wget; then
        wget -q "$1" -O "$2"
    else
        err "Not found download command. 'curl' or 'wget' is required."
    fi
}

# Verifies the downloaded archive against the SHA256SUMS file published with
# the release. Releases created before checksums were introduced do not have
# this file, so verification is skipped with a warning for them.
verify_release_checksum() {
    _archive_path="$1"
    _archive_name="$2"
    _checksums_path="${_temp_dir}/SHA256SUMS"
    _checksums_url="${_url%/*}/SHA256SUMS"

    # Older releases have no SHA256SUMS file, so silence the download error and
    # only print a warning in that case.
    if ! try_download "${_checksums_url}" "${_checksums_path}" 2>/dev/null; then
        println "Warning: checksums are not available for this release; skipping verification."
        return 0
    fi

    _expected=$(grep -F "  ${_archive_name}" "${_checksums_path}" | cut -d' ' -f1)
    if [ -z "${_expected}" ]; then
        err "No checksum found for ${_archive_name} in ${_checksums_url}"
    fi

    if cmd_exists sha256sum; then
        _actual=$(sha256sum "${_archive_path}" | cut -d' ' -f1)
    elif cmd_exists shasum; then
        _actual=$(shasum -a 256 "${_archive_path}" | cut -d' ' -f1)
    elif cmd_exists openssl; then
        _actual=$(openssl dgst -sha256 "${_archive_path}" | cut -d' ' -f2)
    else
        err "No SHA256 utility found (sha256sum, shasum or openssl)"
    fi

    if [ "${_actual}" != "${_expected}" ]; then
        err "Checksum mismatch for ${_archive_name}"
    fi

    println "Checksum verified for ${_archive_name}"
}

# Extracts a zip archive.
#
# Some Windows runner images no longer ship `unzip`, so fall back to PowerShell
# and then to a zip-capable `tar` (bsdtar on macOS).
extract_zip() {
    _zip_archive="$1"
    _zip_dest="$2"

    if cmd_exists unzip; then
        unzip "${_zip_archive}" -d "${_zip_dest}"
        return 0
    fi

    if cmd_exists powershell; then
        _zip_archive_win="${_zip_archive}"
        _zip_dest_win="${_zip_dest}"
        if cmd_exists cygpath; then
            _zip_archive_win="$(cygpath -w "${_zip_archive}")"
            _zip_dest_win="$(cygpath -w "${_zip_dest}")"
        fi
        powershell -NoProfile -NonInteractive -Command \
            "Expand-Archive -LiteralPath '${_zip_archive_win}' -DestinationPath '${_zip_dest_win}' -Force"
        return 0
    fi

    if cmd_exists tar && tar -tf "${_zip_archive}" > /dev/null 2>&1; then
        tar -xf "${_zip_archive}" -C "${_zip_dest}"
        return 0
    fi

    err "No zip extractor found ('unzip', PowerShell or a zip-capable 'tar' is required)."
}

require_cmd() {
    if ! cmd_exists "$1"; then
        err "'$1' is required (command not found)."
    fi
}

cmd_exists() {
    command -v "$1" > /dev/null 2>&1
}

err() {
    println "$1" >&2
    exit 1
}

println() {
    printf '%s installer: %s\n' "${DOTENV_LINTER}" "$1"
}

main "$@" || exit 1
