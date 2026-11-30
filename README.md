<p align="center"><img width="140" src="https://raw.githubusercontent.com/mmdjamali/portkill/main/assets/logo.svg"/></p>
<p align="center">
  <img src="https://skillicons.dev/icons?i=rust,linux" />
  <br/>
  <a href="https://github.com/mmdjamali/portkill/issues"><kbd>🐛 issues</kbd></a>
  <a href="LICENSE"><kbd>📄 MIT</kbd></a>
</p>

<br/><br/>

# 🔌 portkill

A small Linux desktop app that shows which of your processes are listening on TCP ports, and lets you kill them.

Something is sitting on port 3000 again and you don't remember starting it. Open portkill, find the row, click Kill. Each row shows the port, the process name, the folder it was started from, how much memory it's using right now, and its PID.

It's written in Rust with [egui](https://github.com/emilk/egui). I built it while learning Rust, so the code is small and has a lot of comments.

## 📥 Install

There are no packages yet, so build it from source. You need Linux, Rust 1.85 or newer ([rustup](https://rustup.rs)), and the `ss` and `kill` commands (from `iproute2` and `procps`, which most distros already have).

```sh
git clone https://github.com/mmdjamali/portkill
cd portkill
cargo install --path .
```

Then run `portkill`. Run it as your normal user. With `sudo` it would list every service on the machine, and let you kill them.

## ✨ What it shows

| Column | Where it comes from |
|---|---|
| Port | `ss -ltnp` |
| Process | `ss -ltnp` |
| Folder | `/proc/<pid>/cwd`, with your home folder shown as `~` |
| Memory | `VmRSS` in `/proc/<pid>/status`, updated every second |
| PID | `ss -ltnp` |

Only your own processes are listed. Ports owned by other users, like system services, are hidden: `ss` doesn't show their PID to you, and you couldn't kill them without root anyway.

The folder is where the process was started. For `npm run dev` or `cargo run` that's your project folder. System services usually show `/`.

## 🔫 Killing

Kill asks first, then sends SIGTERM (the same as `kill <pid>`), so the process gets a chance to shut down cleanly.

Right before sending it, portkill checks again that the PID still listens on that port. The list might be minutes old by then, and Linux reuses PIDs. It also refuses PID 0 and 1. After a kill the list reloads, and once more half a second later for processes that take a moment to exit.

## 🤝 Contributing

Bug reports and pull requests are welcome. For anything bigger than a small fix, open an [issue](https://github.com/mmdjamali/portkill/issues) first so we can agree on the approach.

### Repo layout

| Path | What it is |
|---|---|
| `src/main.rs` | Parses `ss` output, reads `/proc`, sends the signal. The unit tests are at the bottom. |
| `src/ui.rs` | The window: title bar, table, confirm dialog, styling, and the UI tests |
| `assets/logo.svg` | The logo |

### Running it locally

```sh
cargo run
```

The window draws its own title bar, resize edges and rounded corners, since the OS decorations are turned off.

### Before opening a PR

```sh
cargo test                   # parser tests, plus a UI test that clicks Kill and checks the dialog
cargo clippy --all-targets
```

The UI tests build the wgpu renderer, so the first `cargo test` takes a minute or two.

To see the window without opening it, render it to `target/screenshots/*.png`:

```sh
cargo test -- --ignored screenshots
```

## 📄 License

MIT, see [LICENSE](LICENSE).
