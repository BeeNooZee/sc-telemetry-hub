//! "Actions": list and trigger game actions through the Telemetry API.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Color32, RichText, Ui};
use sc_client::ClientConfig;
use sc_proto::TriggerableAction;

use crate::{fmt, theme, widgets};

enum Msg {
    Listed(Result<Vec<TriggerableAction>, String>),
    Triggered { name: String, result: Result<(i32, String), String> },
}

pub struct ActionsUi {
    actions: Vec<TriggerableAction>,
    loading: bool,
    error: Option<String>,
    search: String,
    hold_ms: HashMap<String, u32>,
    pending: HashSet<String>,
    results: HashMap<String, (String, Color32)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Default for ActionsUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            actions: Vec::new(),
            loading: false,
            error: None,
            search: String::new(),
            hold_ms: HashMap::new(),
            pending: HashSet::new(),
            results: HashMap::new(),
            tx,
            rx,
        }
    }
}

impl ActionsUi {
    fn poll(&mut self) {
        for msg in self.rx.try_iter() {
            match msg {
                Msg::Listed(Ok(mut list)) => {
                    list.sort_by(|a, b| (&a.category, &a.action_name).cmp(&(&b.category, &b.action_name)));
                    self.actions = list;
                    self.loading = false;
                    self.error = None;
                }
                Msg::Listed(Err(e)) => {
                    self.loading = false;
                    self.error = Some(e);
                }
                Msg::Triggered { name, result } => {
                    self.pending.remove(&name);
                    let entry = match result {
                        Ok((status, message)) => {
                            let (lbl, c) = fmt::trigger_status(status);
                            let txt = if message.is_empty() { lbl.to_string() } else { format!("{lbl} — {message}") };
                            (txt, c)
                        }
                        Err(e) => (format!("Erreur : {e}"), theme::BAD),
                    };
                    self.results.insert(name, entry);
                }
            }
        }
    }
}

fn load(ui: &Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    st.loading = true;
    st.error = None;
    let tx = st.tx.clone();
    let cfg = cfg.clone();
    let ctx = ui.ctx().clone();
    rt.spawn(async move {
        let r = sc_client::list_actions(&cfg).await.map_err(|e| e.to_string());
        let _ = tx.send(Msg::Listed(r));
        ctx.request_repaint();
    });
}

fn trigger(ui: &Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig, name: &str, hold: Option<u32>) {
    st.pending.insert(name.to_string());
    st.results.remove(name);
    let tx = st.tx.clone();
    let cfg = cfg.clone();
    let ctx = ui.ctx().clone();
    let name = name.to_string();
    rt.spawn(async move {
        let result = sc_client::trigger_action(&cfg, &name, hold)
            .await
            .map(|r| (r.status, r.message))
            .map_err(|e| e.to_string());
        let _ = tx.send(Msg::Triggered { name, result });
        ctx.request_repaint();
    });
}

pub fn show(ui: &mut Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    st.poll();

    widgets::card(ui, "À savoir", |ui| {
        ui.label(
            RichText::new(
                "Nécessite « Game Telemetry Actions = Oui » dans le jeu \
                 (Options > Comms, FOIP, VR & Head Tracking) ou server.game.telemetry.trigger.actions.enabled = 1.",
            )
            .color(theme::WARN),
        );
        ui.label(
            RichText::new(
                "Les actions de combat sont exclues par le jeu. Une action ne fonctionne que si elle est \
                 disponible dans le contexte actuel (siège, véhicule…).",
            )
            .color(theme::MUTED),
        );
    });
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        let btn = ui.add_enabled(!st.loading, egui::Button::new("Charger les actions"));
        if btn.clicked() {
            load(ui, st, rt, cfg);
        }
        if st.loading {
            ui.spinner();
            ui.label("Chargement…");
        }
        ui.separator();
        ui.label("Rechercher :");
        ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(220.0).hint_text("nom ou catégorie"));
    });
    if let Some(e) = &st.error {
        ui.label(RichText::new(format!("Impossible de charger les actions : {e}")).color(theme::BAD));
    }
    ui.add_space(6.0);

    if st.actions.is_empty() {
        if !st.loading && st.error.is_none() {
            widgets::placeholder(ui, "Aucune action chargée. Cliquez sur « Charger les actions ».");
        }
        return;
    }

    let needle = st.search.trim().to_lowercase();
    let mut groups: BTreeMap<String, Vec<TriggerableAction>> = BTreeMap::new();
    for a in &st.actions {
        if needle.is_empty()
            || a.action_name.to_lowercase().contains(&needle)
            || a.category.to_lowercase().contains(&needle)
        {
            let cat = if a.category.is_empty() { "Sans catégorie".to_string() } else { a.category.clone() };
            groups.entry(cat).or_default().push(a.clone());
        }
    }
    ui.label(
        RichText::new(format!(
            "{} action(s) affichée(s) sur {}",
            groups.values().map(Vec::len).sum::<usize>(),
            st.actions.len()
        ))
        .color(theme::MUTED)
        .size(11.5),
    );

    for (cat, list) in groups {
        egui::CollapsingHeader::new(RichText::new(format!("{cat} ({})", list.len())).color(theme::ACCENT).strong())
            .id_salt(("actions_cat", &cat))
            .default_open(!needle.is_empty())
            .show(ui, |ui| {
                egui::Grid::new(("actions_grid", &cat))
                    .num_columns(4)
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for a in &list {
                            ui.label(RichText::new(&a.action_name).monospace());
                            let hold = if a.holdable {
                                let v = st.hold_ms.entry(a.action_name.clone()).or_insert(0);
                                ui.add(
                                    egui::Slider::new(v, 0..=10_000)
                                        .suffix(" ms")
                                        .text("maintien"),
                                );
                                (*v > 0).then_some(*v)
                            } else {
                                ui.label("");
                                None
                            };
                            let busy = st.pending.contains(&a.action_name);
                            if ui.add_enabled(!busy, egui::Button::new("Déclencher")).clicked() {
                                trigger(ui, st, rt, cfg, &a.action_name, hold);
                            }
                            match st.results.get(&a.action_name) {
                                Some((t, c)) => {
                                    ui.label(RichText::new(t).color(*c));
                                }
                                None if busy => {
                                    ui.spinner();
                                }
                                None => {
                                    ui.label("");
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
    }
}
