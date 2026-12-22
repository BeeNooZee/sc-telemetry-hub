//! "Gains": savings goal with the time left, balance chart and what each contract paid.

use egui::{Align2, Color32, Painter, Pos2, Rect, RichText, Sense, Ui, Vec2};
use sc_core::contracts::{compare, GroupBy};
use sc_core::i18n::tr;
use sc_core::{goal_eta_s, trf, AppConfig, ContractRecord, SessionSummary, TelemetryState};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::{caps, seg_bar, sparkline, text, value_unit};
use super::hub::eta_text;
use super::session::{signed_short, stat_tile, Glyph};
use crate::theme::{self, alpha};
use crate::{data, fmt, widgets};

const GAP: f32 = 12.0;
/// The running session alone gives a usable rate after this long.
const RATE_AFTER_S: f64 = 600.0;
/// Past sessions used for the average rate.
const RATE_SESSIONS: usize = 10;
const MAX_ROWS: usize = 60;

#[derive(Default)]
pub struct EarningsUi {
    /// Goal being typed, kept as text.
    amount: Option<String>,
    /// Comparison instead of the summary.
    pub show_compare: bool,
    compare: super::compare::CompareUi,
}

/// Progress towards the goal, ready to paint.
#[derive(Debug, Clone, Default)]
pub struct GoalView {
    pub name: String,
    pub goal: i64,
    pub balance: Option<i64>,
    pub per_hour: f64,
    /// The rate comes from the past sessions.
    pub from_history: bool,
}

impl GoalView {
    pub fn new(cfg: &AppConfig, s: &TelemetryState, past: &[SessionSummary]) -> Self {
        let now = super::hub::now();
        let live = s.session.duration(now).as_secs_f64() >= RATE_AFTER_S;
        let last = &past[past.len().saturating_sub(RATE_SESSIONS)..];
        let (gain, time) = last.iter().fold((0, 0.0), |(g, t), x| (g + x.uec_delta, t + x.duration_s));
        let average = if time > 0.0 { gain as f64 / (time / 3600.0) } else { 0.0 };
        let from_history = !(live && s.session.uec_per_hour > 0.0) && average > 0.0;
        Self {
            name: cfg.uec_goal_name.trim().to_string(),
            goal: cfg.uec_goal,
            balance: data::actor_state(s).map(|a| a.uec_balance).or(s.session.uec_current),
            per_hour: if from_history { average } else { s.session.uec_per_hour },
            from_history,
        }
    }

    pub fn eta_s(&self) -> Option<f64> {
        goal_eta_s(self.balance?, self.goal, self.per_hour)
    }

    /// Hub module.
    pub(crate) fn paint(&self, p: &Painter, c: Rect) {
        if self.goal <= 0 {
            let at = c.center();
            p.text(at, Align2::CENTER_CENTER, tr("Fixez un objectif dans Gains"), theme::font_bold(15.0), theme::muted());
            return;
        }
        let name = if self.name.is_empty() { tr("Objectif") } else { &self.name };
        text(p, c.min + Vec2::new(0.0, 12.0), Align2::LEFT_CENTER, name, theme::font_bold(20.0), theme::text_bright(), c.width());
        let bal = self.balance.unwrap_or(0);
        let ratio = (bal as f32 / self.goal as f32).clamp(0.0, 1.0);
        value_unit(p, c.min + Vec2::new(0.0, 46.0), Align2::LEFT_CENTER, &format!("{:.0}", ratio * 100.0), 34.0, "%", theme::accent(), theme::muted());
        let left = fmt::group_digits((self.goal - bal).max(0));
        caps(p, Pos2::new(c.right(), c.top() + 36.0), Align2::RIGHT_CENTER, tr("Reste"), 12.0, theme::muted());
        text(p, Pos2::new(c.right(), c.top() + 54.0), Align2::RIGHT_CENTER, &left, theme::font_mono(17.0), theme::text(), c.width() * 0.6);
        seg_bar(p, Rect::from_min_size(c.min + Vec2::new(0.0, 74.0), Vec2::new(c.width(), 12.0)), ratio, theme::accent(), 28);
        caps(p, c.min + Vec2::new(0.0, 104.0), Align2::LEFT_CENTER, tr("Temps estimé"), 12.0, theme::muted());
        text(p, c.min + Vec2::new(0.0, 124.0), Align2::LEFT_CENTER, &eta_text(self.eta_s()), theme::font_mono(20.0), theme::good(), c.width());
    }
}

pub fn show(ui: &mut Ui, cfg: &mut AppConfig, s: &TelemetryState, past: &[SessionSummary], st: &mut EarningsUi) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (on, label) in [(false, tr("Résumé")), (true, tr("Comparateur"))] {
            let c = if st.show_compare == on { theme::primary() } else { theme::muted() };
            if super::journal::touch_button(ui, label, c, Vec2::new(130.0, 38.0)).clicked() {
                st.show_compare = on;
            }
        }
    });
    ui.add_space(8.0);
    if st.show_compare {
        super::compare::show(ui, &mut st.compare, all_contracts(s, past));
        return;
    }
    let goal = GoalView::new(cfg, s, past);
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.0, 1.15, 0.9], h, |ui, i, slot| match i {
            0 => {
                goal_panel(ui, cfg, &goal, st);
                ui.add_space(GAP);
                balance_panel(ui, s, Some(slot));
            }
            1 => contracts_panel(ui, s, past, Some(slot)),
            _ => kinds_panel(ui, s, past, Some(slot)),
        });
        return;
    }
    goal_panel(ui, cfg, &goal, st);
    ui.add_space(GAP);
    balance_panel(ui, s, None);
    ui.add_space(GAP);
    widgets::responsive_columns(ui, 2, 440.0, |ui, i| match i {
        0 => contracts_panel(ui, s, past, None),
        _ => kinds_panel(ui, s, past, None),
    });
}

fn goal_panel(ui: &mut Ui, cfg: &mut AppConfig, g: &GoalView, st: &mut EarningsUi) {
    widgets::panel_tinted(ui, tr("Objectif aUEC"), "ECO-01", theme::accent(), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let edit = |t| egui::TextEdit::singleline(t).font(theme::font_mono(17.0)).margin(egui::Margin::symmetric(8, 8));
            ui.add(edit(&mut cfg.uec_goal_name).hint_text(tr("Pour quoi ? (ex. nouveau vaisseau)")).char_limit(40).desired_width(260.0));
            let mut t = st.amount.clone().unwrap_or_else(|| if cfg.uec_goal > 0 { fmt::group_digits(cfg.uec_goal) } else { String::new() });
            let resp = ui.add(edit(&mut t).hint_text(tr("Montant visé")).char_limit(18).desired_width(160.0));
            ui.label(RichText::new("aUEC").font(theme::font_mono(15.0)).color(theme::muted()));
            if resp.changed() {
                cfg.uec_goal = parse_amount(&t);
                st.amount = Some(t);
            }
            if resp.lost_focus() {
                st.amount = None;
            }
            for (label, add) in [("+100k", 100_000), ("+1M", 1_000_000)] {
                if widgets::hud_button(ui, label, theme::accent()).clicked() {
                    cfg.uec_goal += add;
                    st.amount = None;
                }
            }
            if cfg.uec_goal > 0 && widgets::hud_button(ui, tr("Effacer"), theme::muted()).clicked() {
                cfg.uec_goal = 0;
                st.amount = None;
            }
        });
        ui.add_space(8.0);
        if g.goal <= 0 {
            ui.label(RichText::new(tr("Indiquez un solde à atteindre : le temps de jeu restant est estimé d'après vos gains par heure.")).color(theme::muted()));
            return;
        }
        let bal = g.balance.unwrap_or(0);
        let ratio = (bal as f32 / g.goal as f32).clamp(0.0, 1.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{:.1} %", ratio * 100.0)).font(theme::font_mono(26.0)).color(theme::accent()));
            ui.label(RichText::new(format!("{} / {}", fmt::group_digits(bal), fmt::fmt_uec(g.goal))).font(theme::font_mono(15.0)).color(theme::text()));
        });
        widgets::seg_bar(ui, ratio, theme::accent(), 14.0, 50);
        ui.add_space(6.0);
        let eta = match g.eta_s() {
            Some(s) if s <= 0.0 => tr("Objectif atteint !").to_string(),
            Some(s) => trf!("Encore environ {}", "About {} left", eta_text(Some(s))),
            None => tr("Pas encore de gain par heure pour estimer le temps restant").to_string(),
        };
        ui.label(RichText::new(eta).font(theme::font_bold(18.0)).color(theme::good()));
        if g.per_hour > 0.0 {
            let source = if g.from_history { tr("moyenne des dernières sessions") } else { tr("rythme de cette session") };
            let line = format!("{} aUEC/h · {source}", fmt::group_digits(g.per_hour as i64));
            ui.label(RichText::new(line).color(theme::muted()));
        }
    });
}

/// "2,5M", "750k" or plain digits with any separators.
fn parse_amount(t: &str) -> i64 {
    let t = t.trim().to_lowercase();
    let scale = match t.chars().last() {
        Some('m') => 1e6,
        Some('k') => 1e3,
        _ => 0.0,
    };
    if scale > 0.0 {
        let n: String = t[..t.len() - 1].chars().filter(|c| !c.is_whitespace()).map(|c| if c == ',' { '.' } else { c }).collect();
        return (n.parse::<f64>().unwrap_or(0.0).clamp(0.0, 1e12 / scale) * scale) as i64;
    }
    t.chars().filter(char::is_ascii_digit).take(12).collect::<String>().parse().unwrap_or(0)
}

fn balance_panel(ui: &mut Ui, s: &TelemetryState, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Cette session"), "ECO-02", |ui| {
        let x = &s.session;
        let paid: i64 = x.contracts.iter().filter_map(|c| c.payout).sum();
        let tiles = [
            (Glyph::Coin, tr("Solde"), x.uec_current.map_or("—".into(), fmt::group_digits), "aUEC".to_string(), theme::accent()),
            (Glyph::Rate, tr("Gain"), signed_short(x.uec_delta), "aUEC".into(), if x.uec_delta < 0 { theme::bad() } else { theme::good() }),
            (Glyph::Clock, tr("Par heure"), fmt::group_digits(x.uec_per_hour as i64), tr("rythme moyen").into(), theme::primary()),
            (Glyph::Contract, tr("Contrats"), signed_short(paid), trf!("{} terminés", "{} completed", x.contracts_completed), theme::violet()),
        ];
        let gap = 8.0;
        let cols = if ui.available_width() > 680.0 { 4 } else { 2 };
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for r in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                for (g, cap, val, sub, c) in r {
                    stat_tile(ui, w, *g, cap, val, sub, *c);
                }
            });
        }
        let plot = |ui: &mut Ui, h: f32| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h + 22.0), Sense::hover());
            let p = ui.painter();
            caps(p, r.min + Vec2::new(0.0, 10.0), Align2::LEFT_CENTER, tr("Solde dans le temps"), 12.5, theme::muted());
            if let Some((lo, hi)) = s.uec.min_max() {
                let range = format!("min {}  ·  max {}", fmt::group_digits(lo as i64), fmt::group_digits(hi as i64));
                p.text(Pos2::new(r.right(), r.top() + 10.0), Align2::RIGHT_CENTER, range, theme::font_mono(13.5), theme::muted());
            }
            sparkline(p, Rect::from_min_max(Pos2::new(r.left(), r.top() + 22.0), r.max), &s.uec, theme::accent());
        };
        match slot {
            Some(s) => s.fill_with(ui, 110.0, |ui, h| plot(ui, (h - 40.0).max(60.0))),
            None => plot(ui, 150.0),
        }
    });
}

/// Contracts of the running session then of the past ones, latest first.
fn all_contracts<'a>(s: &'a TelemetryState, past: &'a [SessionSummary]) -> impl Iterator<Item = &'a ContractRecord> {
    s.session.contracts.iter().rev().chain(past.iter().rev().flat_map(|x| x.contracts.iter().rev()))
}

fn table_row(ui: &mut Ui, cells: [(&str, Color32); 4], head: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 6.0, if head { 22.0 } else { 34.0 }), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter();
    if !head {
        theme::horizontal_gradient(p, r, alpha(theme::primary(), 0.06), Color32::TRANSPARENT);
    }
    let font = if head { theme::font_bold(12.0) } else { theme::font_mono(14.5) };
    let edges = [0.0, 0.62, 0.80, 1.0];
    for (i, (t, c)) in cells.into_iter().enumerate() {
        let x = r.left() + 8.0 + edges[i] * (r.width() - 16.0);
        if i == 0 {
            let f = if head { font.clone() } else { theme::font_bold(15.5) };
            text(p, Pos2::new(x, r.center().y), Align2::LEFT_CENTER, t, f, c, r.width() * 0.46);
        } else {
            text(p, Pos2::new(x, r.center().y), Align2::RIGHT_CENTER, t, font.clone(), c, r.width() * 0.2);
        }
    }
}

fn scrolled(ui: &mut Ui, id: &str, slot: Option<&mut Slot>, add: impl FnOnce(&mut Ui)) {
    match slot {
        Some(s) => s.fill_with(ui, 160.0, |ui, h| {
            egui::ScrollArea::vertical().id_salt(id).max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, add);
        }),
        None => add(ui),
    }
}

fn contracts_panel(ui: &mut Ui, s: &TelemetryState, past: &[SessionSummary], slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Contrats terminés"), "ECO-03", |ui| {
        let m = theme::muted();
        table_row(ui, [(tr("CONTRAT"), m), (tr("DATE"), m), (tr("DURÉE"), m), (tr("GAIN"), m)], true);
        scrolled(ui, "earn_contracts", slot, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let mut n = 0;
            for c in all_contracts(s, past).take(MAX_ROWS) {
                let at = c.at.map_or("—".into(), |d| d.format("%d/%m %H:%M").to_string());
                let dur = format!("{:.0} min", (c.duration_s / 60.0).max(1.0));
                let (pay, pc) = c.payout.map_or(("?".into(), m), |v| (signed_short(v), theme::good()));
                table_row(ui, [(&c.title, theme::text_bright()), (&at, m), (&dur, theme::text()), (&pay, pc)], false);
                n += 1;
            }
            if n == 0 {
                widgets::placeholder(ui, tr("Les contrats que vous suivez dans le mobiGlas apparaissent ici une fois terminés."));
            }
        });
    });
}

/// Average by contract title: which ones pay best for the time spent.
fn kinds_panel(ui: &mut Ui, s: &TelemetryState, past: &[SessionSummary], slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Les plus rentables"), "ECO-04", |ui| {
        let mut kinds = compare(all_contracts(s, past), GroupBy::Contract, None);
        kinds.retain(|k| k.paid > 0);
        let m = theme::muted();
        table_row(ui, [(tr("CONTRAT"), m), (tr("FAITS"), m), (tr("MOYENNE"), m), ("aUEC/H", m)], true);
        scrolled(ui, "earn_kinds", slot, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for k in kinds.iter().take(MAX_ROWS) {
                let (n, avg, ph) = (k.paid.to_string(), fmt::group_digits(k.average()), fmt::group_digits(k.per_hour() as i64));
                table_row(ui, [(&k.name, theme::text_bright()), (&n, m), (&avg, theme::text()), (&ph, theme::accent())], false);
            }
            if kinds.is_empty() {
                widgets::placeholder(ui, tr("Pas encore de contrat payé."));
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("Le jeu n'annonce pas le paiement d'un contrat : c'est la hausse du solde juste après sa fin qui est retenue."))
                    .font(theme::font_body(13.5))
                    .color(m),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::parse_amount;

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("1 500 000"), 1_500_000);
        assert_eq!(parse_amount("2,5M"), 2_500_000);
        assert_eq!(parse_amount("750k"), 750_000);
        assert_eq!(parse_amount("abc"), 0);
        assert_eq!(parse_amount(""), 0);
        assert_eq!(parse_amount("m"), 0);
    }
}
