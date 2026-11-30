# portkill

A small Linux desktop app that lists the processes listening on TCP ports and lets you kill them.

Built with Rust and [egui](https://github.com/emilk/egui) as a learning project.

## Features

- Lists listening TCP ports from `ss -ltnp`, sorted by port
- Shows the process name, the folder it was started from, its PID and live memory use
- Kill button per row: asks for confirmation, then sends SIGTERM
- Refresh button; the list also reloads itself after a kill
- Errors (e.g. permission denied) are shown in the window
- Dark, compact look with a custom title bar, using your system fonts

Only your own processes are listed: ports owned by other users (system services) are hidden, since you cannot kill them.

## Requirements

- Linux with `ss` (iproute2) and `kill` (procps)
- Rust (install with [rustup](https://rustup.rs))

## Run

```sh
cargo run --release
```

Run it as your normal user, not with `sudo`.

## Test

```sh
cargo test
```

To render the window to `target/screenshots/*.png` without opening it:

```sh
cargo test -- --ignored screenshots
```

## License

[MIT](LICENSE)
