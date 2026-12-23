#!/bin/sh
# Installs a release build (`make build`) for the current user, and starts the agent.
# Everything goes to ~/.local and ~/.config/systemd/user. Only the udev rule for security keys
# needs root, so this prints that command instead of running it.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
built=${CARGO_TARGET_DIR:-"$root/target"}/release
bin=$HOME/.local/bin
data=${XDG_DATA_HOME:-$HOME/.local/share}
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user

for program in sspd ssp secret-sparrow; do
  [ -x "$built/$program" ] || { echo "$built/$program is missing, run make build first" >&2; exit 1; }
done

mkdir -p "$bin" "$units" "$data/applications" "$data/icons/hicolor/128x128/apps"
for program in sspd ssp secret-sparrow; do
  # A new file, so a running program keeps the old one until it restarts.
  install -m 755 "$built/$program" "$bin/$program.new"
  mv "$bin/$program.new" "$bin/$program"
done
install -m 644 "$root/desktop/src-tauri/icons/128x128.png" \
  "$data/icons/hicolor/128x128/apps/secret-sparrow.png"
sed "s|{{exec}}|$bin/secret-sparrow|; s|{{icon}}|secret-sparrow|" \
  "$root/desktop/linux/secret-sparrow.desktop" >"$data/applications/secret-sparrow.desktop"
sed "s|^ExecStart=.*|ExecStart=$bin/sspd|" "$root/packaging/linux/sspd.service" >"$units/sspd.service"

if systemctl --user daemon-reload 2>/dev/null; then
  systemctl --user enable sspd.service
  systemctl --user restart sspd.service
else
  echo "No systemd user session here. Start $bin/sspd yourself, or let the app start it."
fi

case ":$PATH:" in
  *":$bin:"*) ;;
  *) echo "Add $bin to your PATH to use ssp in a terminal." ;;
esac
echo "Installed. Open Secret Sparrow from your app menu, or run $bin/secret-sparrow."
echo "For a security key, also run:"
echo "  sudo install -m 644 $root/packaging/linux/70-secret-sparrow-fido2.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger"
