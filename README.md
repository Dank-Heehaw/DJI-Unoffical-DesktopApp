# DJI Mic Mini unofficial desktop app

Native Windows controller for a DJI Mic Mini / Mic Mini 2 receiver. It talks to the receiver over USB, shows live status, and changes the usual settings without DJI Mimo.

This project is not affiliated with DJI.

## What it does

- Finds a Mic Mini family receiver (`2CA3:4011`)
- Reads live status: link, firmware, battery, audio level, gain dial, toggles
- Writes safe settings: noise cancel, low cut, stereo, safety track, clip limiter, auto-off, LEDs, camera power, voice tone

Firmware updates, reboot, factory reset, and other destructive commands are not implemented.

## Hardware path

Settings travel over USB to the **receiver**, not over Bluetooth to a transmitter. A transmitter paired to Windows as a headset can carry audio, but it does not expose this control channel.

On Windows the receiver is a composite USB device:

- Interface 0: HID
- Interface 1 / 3: USB audio
- Interface 6: vendor control channel (bulk OUT `0x06`, IN `0x86`)

Recording works with the stock Windows audio driver. Changing settings needs WinUSB on **Interface 6 only**. Do not replace the drivers on Interface 0 or the audio interfaces.

## Build and run

```powershell
cargo run
```

USB probe without opening the window:

```powershell
cargo run -- --probe
```

## Tests

```powershell
cargo test
```

## Protocol notes

The receiver speaks DJI DUML frames on the control interface. Community documentation of that wire protocol was used as a reference; this app is an independent implementation.

## Original project notes

The notes below are the starting brief for this repo.

Approach:

1. Sanity-check the idea and lay out a plan rather than diving in blindly.
2. Start from the official Android APK and the companion-app protocol, then build a native desktop app.

Connectivity: pair or plug in the DJI mic and confirm whether the control path is USB or Bluetooth.

Risks: if the device accepts malformed writes without validating them, there is a chance of bad state. Test writes on your own hardware before sharing a build.

Firmware: the first version does not reverse-engineer or flash firmware.

Credits to Bogdan-Mihai Mosteanu for his help and advice.
