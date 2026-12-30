#!/bin/sh
# ripgrep.sh FOLDER
# Prints the path of the ripgrep that Hermes v1.0.8 uses (`pm/lock.json`), and downloads it into FOLDER once.
# Another version can skip other files or write other messages, so the answers of Hermes count only for this one.
set -eu
version=15.2.0
case "$(uname -s) $(uname -m)" in
"Linux x86_64") build=x86_64-unknown-linux-musl sum=33e15bcf1624b25cdd2a55813a47a2f95dbe126268203e76aa6a585d1e7b149c ;;
"Linux aarch64") build=aarch64-unknown-linux-musl sum=800b1e7206afe799dfb5a6901f23147cfaabe0e52210538100f61e86e1740915 ;;
"Darwin x86_64") build=x86_64-apple-darwin sum=af7825fcc69a2afc7a7aea55fc9af90e26421d8f20fe59df32e233c0b8a231c1 ;;
"Darwin arm64") build=aarch64-apple-darwin sum=3750b2e93f37e0c692657da574d7019a101c0084da05a790c83fd335bad973e4 ;;
*) echo "no ripgrep for this computer" >&2 && exit 1 ;;
esac
name=ripgrep-$version-$build
if [ ! -x "$1/$name/rg" ]; then
    mkdir -p "$1"
    new=$(mktemp -d "$1/new.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    curl --fail --silent --show-error --location --retry 3 --output "$new/archive" \
        "https://github.com/BurntSushi/ripgrep/releases/download/$version/$name.tar.gz"
    if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi
    echo "$sum  $new/archive" | $check --check >/dev/null
    tar -xzf "$new/archive" -C "$new"
    # Another run can be faster. Its folder is the same.
    mv "$new/$name" "$1/$name" 2>/dev/null || [ -x "$1/$name/rg" ]
fi
echo "$1/$name/rg"
