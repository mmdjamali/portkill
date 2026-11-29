use eframe::egui;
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

        // Process info looks like: users:(("sshd",pid=812,fd=3))
        // It's missing when the socket belongs to another user.
        // ponytail: only the first process is taken; sockets shared by several processes show one.
        let process = line
            .split_once("((\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(name, _)| name.to_string());
        let pid = line
            .split_once("pid=")
            .and_then(|(_, rest)| rest.split(',').next())
            .and_then(|pid| pid.parse().ok());

        listeners.push(Listener { port, process, pid });
    }

    listeners.sort_by_key(|l| l.port);
    listeners
}

/// Run `ss -ltnp` and parse its output.
fn list_listeners() -> Result<Vec<Listener>, String> {
    let output = Command::new("ss")
        .arg("-ltnp")
        .output()
        .map_err(|e| format!("Failed to run ss: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ss failed: {}", stderr.trim()));
    }

    Ok(parse_ss(&String::from_utf8_lossy(&output.stdout)))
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
    fn parses_sample_output_sorted_by_port() {
        let listeners = parse_ss(SAMPLE);
        assert_eq!(
            listeners,
            vec![
                Listener {
                    port: 22,
                    process: Some("sshd".into()),
                    pid: Some(812)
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
    fn empty_output_gives_no_listeners() {
        assert_eq!(parse_ss(""), vec![]);
    }
}
