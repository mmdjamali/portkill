use eframe::egui;
use std::io::ErrorKind;
use std::process::Command;

/// One process listening on a TCP port.
#[derive(Debug, PartialEq)]
struct Listener {
    port: u16,
    process: Option<String>,
    pid: Option<u32>,
}

/// Parse the text output of `ss -ltnp` into a list of listeners.
/// Lines that don't look like a LISTEN row (e.g. the header) are skipped.
fn parse_ss(output: &str) -> Vec<Listener> {
    let mut listeners = Vec::new();

    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 5 || fields[0] != "LISTEN" {
            continue;
        }

        // Local address is the 4th column: "0.0.0.0:22", "[::]:22", "127.0.0.53%lo:53".
        // The port is always after the last ':'.
        let Some((_, port)) = fields[3].rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port.parse() else {
            continue;
        };

        let (process, pid) = parse_process(line).unzip();

        listeners.push(Listener { port, process, pid });
    }

    listeners.sort_by_key(|l| l.port);
    listeners
}

/// Get the name and PID of the last process at the end of an `ss` line, e.g.
/// `users:(("sshd",pid=812,fd=4),("sshd",pid=900,fd=4))` gives ("sshd", 900).
/// Returns None when the socket belongs to another user (no process info).
///
/// `ss` prints names raw, so a process can call itself `a",pid=1,fd=3`.
/// That's why we read from the end: the final `",pid=N,fd=M))` is always real.
fn parse_process(line: &str) -> Option<(String, u32)> {
    let users = line
        .split_once("users:(")?
        .1
        .trim_end()
        .strip_suffix("))")?;
    let (rest, _fd) = users.rsplit_once(",fd=")?;
    let (rest, pid) = rest.rsplit_once("\",pid=")?;
    let (_, name) = rest.rsplit_once("(\"")?;
    Some((name.to_string(), pid.parse().ok()?))
}

/// Run `ss -ltnp` and parse its output.
fn list_listeners() -> Result<Vec<Listener>, String> {
    let output = Command::new("ss")
        .arg("-ltnp")
        .output()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "`ss` not found. Install the iproute2 package.".to_string(),
            _ => format!("Failed to run ss: {e}"),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ss failed: {}", stderr.trim()));
    }

    let mut listeners = parse_ss(&String::from_utf8_lossy(&output.stdout));
    // Hide sockets owned by other users (no visible PID): we can't kill them anyway.
    listeners.retain(|l| l.pid.is_some());
    Ok(listeners)
}

/// Send SIGTERM to a process using the `kill` command.
fn kill_process(pid: u32) -> Result<(), String> {
    // Safety net: `kill 0` or a negative PID would signal whole process groups,
    // and PID 1 is init/systemd.
    if pid <= 1 || pid > i32::MAX as u32 {
        return Err(format!("Refusing to kill invalid PID {pid}"));
    }

    let output = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .output()
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => "`kill` not found. Install the procps package.".to_string(),
            _ => format!("Failed to run kill: {e}"),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("Failed to kill PID {pid}: {}", stderr.trim()))
    }
}

/// Resident memory (RSS) of a process in bytes, read from /proc/<pid>/status.
fn memory_bytes(pid: u32) -> Option<u64> {
    parse_vmrss(&std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?)
}

/// Find the `VmRSS:   12345 kB` line and return it in bytes.
fn parse_vmrss(status: &str) -> Option<u64> {
    let kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse()
        .ok()?;
    Some(kb * 1024)
}

/// The folder a process was started from (its working directory), with the
/// home folder shown as `~`. None if we can't read it (process exited, no permission).
fn process_dir(pid: u32) -> Option<String> {
    let dir = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    let dir = dir.to_string_lossy().into_owned();
    let home = std::env::var("HOME").unwrap_or_default();
    Some(match dir.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => dir,
    })
}

/// The app's state: either the list of listeners, or the error from loading it.
struct App {
    listeners: Result<Vec<Listener>, String>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| match &self.listeners {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Ok(listeners) => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("listeners")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.strong("Port");
                            ui.strong("Process");
                            ui.strong("PID");
                            ui.end_row();

                            for l in listeners {
                                ui.label(l.port.to_string());
                                ui.label(l.process.as_deref().unwrap_or("-"));
                                ui.label(l.pid.map_or("-".to_string(), |pid| pid.to_string()));
                                ui.end_row();
                            }
                        });
                });
            }
        });
    }
}

fn main() -> eframe::Result {
    let app = App {
        listeners: list_listeners(),
    };
    eframe::run_native(
        "portkill",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(app))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"State  Recv-Q Send-Q Local Address:Port  Peer Address:PortProcess
LISTEN 0      4096         0.0.0.0:8025       0.0.0.0:*
LISTEN 0      512        127.0.0.1:39195      0.0.0.0:*    users:(("claude",pid=1687591,fd=23))
LISTEN 0      4096   127.0.0.53%lo:53         0.0.0.0:*
LISTEN 0      128             [::]:22            [::]:*    users:(("sshd",pid=812,fd=4),("sshd",pid=900,fd=4))
"#;

    #[test]
    fn spoofed_process_name_cannot_fake_the_pid() {
        // Real `ss` output for a process that named itself `a",pid=1,fd=3`.
        let line = r#"LISTEN 0      128        127.0.0.1:41169      0.0.0.0:*    users:(("a",pid=1,fd=3",pid=124823,fd=4))  "#;
        assert_eq!(
            parse_ss(line),
            vec![Listener {
                port: 41169,
                process: Some(r#"a",pid=1,fd=3"#.into()),
                pid: Some(124823)
            }]
        );
    }

    #[test]
    fn parses_sample_output_sorted_by_port() {
        let listeners = parse_ss(SAMPLE);
        assert_eq!(
            listeners,
            vec![
                Listener {
                    port: 22,
                    process: Some("sshd".into()),
                    pid: Some(900)
                },
                Listener {
                    port: 53,
                    process: None,
                    pid: None
                },
                Listener {
                    port: 8025,
                    process: None,
                    pid: None
                },
                Listener {
                    port: 39195,
                    process: Some("claude".into()),
                    pid: Some(1687591)
                },
            ]
        );
    }

    #[test]
    fn malformed_lines_are_skipped_without_panicking() {
        let junk = "LISTEN\nLISTEN 0 1 noport 0.0.0.0:*\nLISTEN 0 1 1.2.3.4:http 0.0.0.0:*\nLISTEN 0 1 1.2.3.4:99999 0.0.0.0:*\ngarbage";
        assert_eq!(parse_ss(junk), vec![]);
    }

    #[test]
    fn reads_rss_from_proc_status() {
        let status = "Name:\tnode\nVmPeak:\t  900000 kB\nVmRSS:\t   51200 kB\nThreads:\t11\n";
        assert_eq!(parse_vmrss(status), Some(51200 * 1024));
        // Kernel threads have no VmRSS line.
        assert_eq!(parse_vmrss("Name:\tkthreadd\n"), None);
    }

    #[test]
    fn empty_output_gives_no_listeners() {
        assert_eq!(parse_ss(""), vec![]);
    }
}
