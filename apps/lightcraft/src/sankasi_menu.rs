//! Sankasi OS top-bar menu: the app publishes its menu to
//! `$XDG_RUNTIME_DIR/sankasi/app-menus/sankasi-photo-lab.json` and takes
//! commands back over the `$XDG_RUNTIME_DIR/sankasi/app-commands/sankasi-photo-lab`
//! FIFO, so the desktop's top bar shows the menus and the window draws no
//! menu row of its own. Installed only in a Sankasi session; elsewhere the
//! in-window menu row stays.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use lightcraft_ui_egui::LightcraftApp;
use lightcraft_ui_egui::menubar::{MenuNode, display_item_label, display_submenu_label, menu_bar, run_native_command, shortcut_text};
use serde_json::{Value, json};

const APP_ID: &str = "sankasi-photo-lab";

/// Whether this process runs in a Sankasi session.
pub fn in_sankasi_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.to_ascii_lowercase().contains("sankasi")) && std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|v| !v.is_empty())
}

/// The published menu and the command inbox.
pub struct SankasiMenu {
    rx: Receiver<String>,
    model: PathBuf,
    written: String,
}

/// Install the Sankasi menu for `app`. `None` off Sankasi or when the files
/// cannot be made; the app then keeps its in-window menu row.
pub fn install(app: &mut LightcraftApp, ctx: &egui::Context) -> Option<SankasiMenu> {
    if !in_sankasi_session() {
        return None;
    }
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let model = runtime.join("sankasi/app-menus").join(format!("{APP_ID}.json"));
    let inbox = runtime.join("sankasi/app-commands").join(APP_ID);
    fs::create_dir_all(model.parent()?).ok()?;
    fs::create_dir_all(inbox.parent()?).ok()?;
    if !inbox.exists() {
        let made = std::process::Command::new("mkfifo").arg(&inbox).status().ok()?;
        if !made.success() {
            return None;
        }
    }
    let (tx, rx) = channel();
    let fifo = fs::OpenOptions::new().read(true).write(true).open(&inbox).ok()?;
    let wake = ctx.clone();
    std::thread::Builder::new()
        .name("sankasi-menu-commands".into())
        .spawn(move || {
            for line in BufReader::new(fifo).lines() {
                let Ok(line) = line else { break };
                let line = line.trim().to_owned();
                if !line.is_empty() && tx.send(line).is_err() {
                    break;
                }
                wake.request_repaint();
            }
        })
        .ok()?;
    app.native_menu = true;
    Some(SankasiMenu { rx, model, written: String::new() })
}

impl SankasiMenu {
    /// Run queued commands, then republish the menu when it changed.
    pub fn update(&mut self, app: &mut LightcraftApp) {
        while let Ok(line) = self.rx.try_recv() {
            let (id, params) = match line.split_once('|') {
                Some((id, rest)) => (id.to_owned(), serde_json::from_str::<Value>(rest).unwrap_or(Value::Null)),
                None => (line, Value::Null),
            };
            // run_native_command only reports Quit for app.quit and does nothing: the
            // frame loop polls app.ui.quit every frame, so set it here or the FIFO
            // quit never reaches the window (seen on PC2, c2-photo-lab 28 Dec).
            if id == "app.quit" {
                app.ui.quit = true;
            } else {
                run_native_command(app, &id, params);
            }
        }
        let menus: Vec<Value> = menu_bar(app)
            .into_iter()
            .filter_map(|(title, nodes)| {
                let items = lower_nodes(&nodes);
                if items.is_empty() {
                    None
                } else {
                    Some(json!({"title": lightcraft_ui_egui::i18n::tr(&title), "items": items}))
                }
            })
            .collect();
        let text = json!({"version": 2, "app": APP_ID, "menu": menus}).to_string();
        if text != self.written {
            let tmp = self.model.with_extension("json.tmp");
            if fs::write(&tmp, &text).is_ok() && fs::rename(&tmp, &self.model).is_ok() {
                self.written = text;
            }
        }
    }
}

impl Drop for SankasiMenu {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.model);
    }
}

fn lower_nodes(nodes: &[MenuNode]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for n in nodes {
        match n {
            MenuNode::Separator => {
                if !matches!(out.last(), Some(v) if v.get("separator").is_some()) && !out.is_empty() {
                    out.push(json!({"separator": true}));
                }
            }
            MenuNode::Submenu { id, label, children } => {
                let sub = lower_nodes(children);
                if !sub.is_empty() {
                    out.push(json!({"label": display_submenu_label(id.as_deref(), label), "submenu": sub}));
                }
            }
            MenuNode::Item { id, params, label, shortcut, enabled, checked } => {
                let mut item = json!({"label": display_item_label(id, params, label), "command": MenuNode::key(id, params), "enabled": enabled});
                if let Some(sc) = shortcut {
                    item["shortcut"] = json!(shortcut_text(sc, false));
                }
                if let Some(on) = checked {
                    item["checked"] = json!(on);
                }
                out.push(item);
            }
        }
    }
    while matches!(out.last(), Some(v) if v.get("separator").is_some()) {
        out.pop();
    }
    out
}
