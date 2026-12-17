# Power Switch

A COSMIC panel applet for Lenovo laptops that controls the battery charging
mode and the BIOS graphics mode from the panel popup.

## Features

- Shows battery capacity, charging status, and battery health.
- Switches between **Conservation** (`Long_Life`) and **Standard** charging.
- Switches between **Hybrid** and **Discrete** BIOS graphics modes.
- Shows the graphics mode the system booted with and reminds you to restart
  when the configured mode differs.
- Refreshes its state every 5 seconds.

## Requirements

- COSMIC desktop on Wayland.
- A Lenovo laptop exposing:
  - `/sys/class/power_supply/BAT0` with `charge_types`, `capacity`, `status`,
    `energy_full`, and `energy_full_design`.
  - The Intel iGPU at `/sys/bus/pci/devices/0000:00:02.0`. Its presence is used
    to detect whether the machine booted in Hybrid mode.
- A privileged helper at `/usr/local/bin/power-switch-helper`, callable through
  passwordless `sudo -n`. The helper is not included in this repository.

### Helper contract

The applet invokes the helper with these exact arguments:

| Invocation | Expected behavior |
| --- | --- |
| `sudo -n /usr/local/bin/power-switch-helper charge Long_Life` | Enable conservation charging |
| `sudo -n /usr/local/bin/power-switch-helper charge Standard` | Enable standard charging |
| `sudo -n /usr/local/bin/power-switch-helper gpu-get` | Print `Dynamic Graphics` or `Discrete Graphics` |
| `sudo -n /usr/local/bin/power-switch-helper gpu "Dynamic Graphics"` | Configure Hybrid graphics for the next boot |
| `sudo -n /usr/local/bin/power-switch-helper gpu "Discrete Graphics"` | Configure Discrete graphics for the next boot |

A non-zero exit status is shown in the popup as an error. Configure
`sudoers` or polkit so only the required helper commands run without a
password prompt.

## Build

```sh
cargo build --release
```

The binary is written to
`target/release/cosmic-ext-applet-power-switch`.

## Install

For the current user, install the binary and desktop entry:

```sh
install -Dm755 target/release/cosmic-ext-applet-power-switch \
  ~/.local/bin/cosmic-ext-applet-power-switch
install -Dm644 io.github.blume.CosmicExtAppletPowerSwitch.desktop \
  ~/.local/share/applications/io.github.blume.CosmicExtAppletPowerSwitch.desktop
```

Make sure `~/.local/bin` is in `PATH`; the desktop entry launches
`cosmic-ext-applet-power-switch` by name. You may instead install the binary
and desktop entry system-wide under `/usr/local/bin` and
`/usr/share/applications`.

After installation, add **Power Switch** to a COSMIC panel and install the
helper described above. Graphics mode changes take effect on the next boot.

## License

GPL-3.0-only. See the SPDX identifier in `src/main.rs` and `Cargo.toml`.
