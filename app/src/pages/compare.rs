//! Contract comparison, in the earnings page: a ranking, and up to three kinds side by side.

use egui::{Align2, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use sc_core::contracts::{compare, ContractKind, GroupBy};
use sc_core::i18n::tr;
use sc_core::{trf, ContractRecord};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::{caps, seg_bar, text};
use super::journal::touch_button;
use crate::theme::{self, alpha};
use crate::{fmt, widgets};

/// Kinds shown side by side.
const PICKED: usize = 3;
/// Below this many paid runs, the average means little.
const FEW: u32 = 3;
const MAX_ROWS: usize = 60;

#[derive(Default)]
pub struct CompareUi {
    by: GroupBy,
    /// Days looked at; 0 = all.
    days: i64,
    sort: usize,
    /// Keys chosen by the player.
    picked: Vec<String>,
}

type Metric = (&'static str, fn(&ContractKind) -> f64, fn(f64) -> String);
const METRICS: [Metric; 4] = [
    ("Gain par heure", ContractKind::per_hour, digits),
    ("Gain moyen", |k| k.average() as f64, digits),
    ("Durée", ContractKind::average_time_s, minutes),
    ("Nombre", |k| f64::from(k.runs), |v| format!("{v:.0}")),
];
/// The shortest is the best there.
const DURATION: usize = 2;

fn digits(v: f64) -> String {
    fmt::group_digits(v as i64)
}

fn minutes(s: f64) -> String {
    format!("{:.0} min", (s / 60.0).max(1.0))
}

fn name(k: &ContractKind) -> &str {
    if k.name.is_empty() { tr("Donneur inconnu") } else { &k.name }
}

/// Ranking of the kinds that can be compared on `metric`, then the unpaid ones.
fn ranked(mut kinds: Vec<ContractKind>, metric: usize) -> Vec<ContractKind> {
    let get = METRICS[metric].1;
    kinds.sort_by(|a, b| {
        let order = if metric == DURATION { get(a).total_cmp(&get(b)) } else { get(b).total_cmp(&get(a)) };
        (a.paid == 0).cmp(&(b.paid == 0)).then(order)
    });
    kinds
}

pub fn show<'a>(ui: &mut Ui, st: &mut CompareUi, records: impl Iterator<Item = &'a ContractRecord>) {
    let since = (st.days > 0).then(|| chrono::Local::now() - chrono::Duration::days(st.days));
    let kinds = ranked(compare(records, st.by, since), st.sort);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        let h = Vec2::new(0.0, 36.0);
        let choice = |ui: &mut Ui, on: bool, label: &str| {
            touch_button(ui, label, if on { theme::primary() } else { theme::muted() }, h).clicked()
        };
        for (by, label) in [(GroupBy::Contract, tr("Par contrat")), (GroupBy::Giver, tr("Par donneur"))] {
            if choice(ui, st.by == by, label) && st.by != by {
                st.by = by;
                st.picked.clear();
            }
        }
        ui.add_space(14.0);
        for (days, label) in [(0, tr("Toujours")), (30, tr("30 jours")), (7, tr("7 jours"))] {
            if choice(ui, st.days == days, label) {
                st.days = days;
            }
        }
    });
    ui.add_space(8.0);
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.0, 1.25], h, |ui, i, slot| match i {
            0 => ranking_panel(ui, st, &kinds, Some(slot)),
            _ => side_panel(ui, st, &kinds, Some(slot)),
        });
        return;
    }
    side_panel(ui, st, &kinds, None);
    ui.add_space(12.0);
    ranking_panel(ui, st, &kinds, None);
}

fn ranking_panel(ui: &mut Ui, st: &mut CompareUi, kinds: &[ContractKind], slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Classement"), "CMP-02", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (i, m) in METRICS.iter().enumerate() {
                let c = if st.sort == i { theme::accent() } else { theme::muted() };
                if touch_button(ui, &sc_core::i18n::tr_dyn(m.0), c, Vec2::new(0.0, 36.0)).clicked() {
                    st.sort = i;
                }
            }
        });
        ui.add_space(6.0);
        let (_, get, show) = METRICS[st.sort];
        let top = kinds.iter().filter(|k| k.paid > 0).map(get).fold(1e-6, f64::max);
        let mut rows = |ui: &mut Ui| {
            for k in kinds.iter().take(MAX_ROWS) {
                let on = st.picked.contains(&k.key);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 6.0, 50.0), Sense::click());
                let p = ui.painter();
                if on || resp.hovered() {
                    p.rect_filled(r, 0.0, alpha(theme::primary(), if on { 0.14 } else { 0.06 }));
                }
                if on {
                    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, theme::primary());
                }
                let r = r.shrink2(Vec2::new(9.0, 0.0));
                let y = r.top() + 15.0;
                let paid = k.paid > 0;
                let value = if paid || st.sort == 3 { show(get(k)) } else { tr("Gain non vu").to_string() };
                let c = if paid { theme::accent() } else { theme::muted() };
                let v = text(p, Pos2::new(r.right(), y), Align2::RIGHT_CENTER, &value, theme::font_mono(16.0), c, r.width() * 0.4);
                let few = if paid && k.paid < FEW { format!(" · {}", tr("à confirmer")) } else { String::new() };
                let runs = format!("x{}{few}", k.runs);
                let n = text(p, Pos2::new(v.left() - 12.0, y), Align2::RIGHT_CENTER, &runs, theme::font_mono(13.0), theme::muted(), r.width() * 0.35);
                let w = n.left() - r.left() - 10.0;
                text(p, Pos2::new(r.left(), y), Align2::LEFT_CENTER, name(k), theme::font_bold(17.0), theme::text_bright(), w);
                let bar = Rect::from_min_size(Pos2::new(r.left(), r.top() + 31.0), Vec2::new(r.width(), 9.0));
                let ratio = if paid || st.sort == 3 { (get(k) / top) as f32 } else { 0.0 };
                seg_bar(p, bar, ratio, if on { theme::primary() } else { theme::accent() }, 40);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    if on {
                        st.picked.retain(|x| *x != k.key);
                    } else {
                        if st.picked.len() == PICKED {
                            st.picked.remove(0);
                        }
                        st.picked.push(k.key.clone());
                    }
                }
            }
            if kinds.is_empty() {
                widgets::placeholder(ui, tr("Aucun contrat terminé sur cette période."));
            }
        };
        match slot {
            Some(s) => s.fill_with(ui, 140.0, |ui, h| {
                egui::ScrollArea::vertical().id_salt("cmp_rank").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, rows);
            }),
            None => rows(ui),
        }
    });
}

/// (caption, text, value to compare, smaller is better)
type Line = (&'static str, String, Option<f64>, bool);

fn lines(k: &ContractKind) -> [Line; 6] {
    let paid = k.paid > 0;
    let or = |t: String| if paid { t } else { "—".into() };
    let num = |v: f64| paid.then_some(v);
    [
        (tr("Gain moyen"), or(digits(k.average() as f64)), num(k.average() as f64), false),
        (tr("Durée moyenne"), or(minutes(k.average_time_s())), num(k.average_time_s()), true),
        (tr("Meilleur gain"), or(digits(k.best as f64)), None, false),
        (tr("Plus petit gain"), or(digits(k.worst as f64)), None, false),
        (tr("Terminés"), if k.paid == k.runs { k.runs.to_string() } else { trf!("{} dont {} payés", "{}, {} paid", k.runs, k.paid) }, None, false),
        (tr("Dernier"), k.last.map_or("—".into(), |d| d.format("%d/%m/%Y").to_string()), None, false),
    ]
}

fn side_panel(ui: &mut Ui, st: &CompareUi, kinds: &[ContractKind], slot: Option<&mut Slot>) {
    // The best two until the player chooses.
    let mut shown: Vec<&ContractKind> = st.picked.iter().filter_map(|key| kinds.iter().find(|k| k.key == *key)).collect();
    if shown.is_empty() {
        shown = kinds.iter().filter(|k| k.paid > 0).take(2).collect();
    }
    widgets::panel_tinted(ui, tr("Côte à côte"), "CMP-01", theme::accent(), |ui| {
        ui.label(RichText::new(tr("Touchez jusqu'à trois lignes du classement pour les comparer.")).color(theme::muted()));
        ui.add_space(6.0);
        if shown.is_empty() {
            widgets::placeholder(ui, tr("Pas encore de contrat payé."));
        } else {
            cards(ui, &shown);
            ui.add_space(6.0);
            ui.label(RichText::new(verdict(&shown)).font(theme::font_bold(17.0)).color(theme::good()));
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr("La durée est le temps pendant lequel le contrat était suivi dans le mobiGlas. Le gain est la hausse du solde juste après sa fin."))
                .font(theme::font_body(13.5))
                .color(theme::muted()),
        );
        if let Some(s) = slot {
            s.fill(ui);
        }
    });
}

fn cards(ui: &mut Ui, shown: &[&ContractKind]) {
    let gap = 10.0;
    let w = (ui.available_width() - gap * (shown.len() as f32 - 1.0)) / shown.len() as f32;
    let all: Vec<_> = shown.iter().map(|k| lines(k)).collect();
    let top = shown.iter().map(|k| k.per_hour()).fold(0.0, f64::max);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 262.0), Sense::hover());
    for (i, k) in shown.iter().enumerate() {
        let r = Rect::from_min_size(row.min + Vec2::new(i as f32 * (w + gap), 0.0), Vec2::new(w, row.height()));
        let p = ui.painter();
        let first = shown.len() > 1 && k.paid > 0 && k.per_hour() >= top;
        let edge = if first { theme::good() } else { theme::line_bright() };
        p.add(egui::Shape::convex_polygon(widgets::chamfer(r, 9.0), alpha(theme::primary(), 0.04), Stroke::new(1.0, edge)));
        let c = r.shrink2(Vec2::new(12.0, 10.0));
        text(p, c.min + Vec2::new(0.0, 10.0), Align2::LEFT_CENTER, name(k), theme::font_bold(18.0), theme::text_bright(), c.width());
        let rate = if k.paid > 0 { digits(k.per_hour()) } else { "—".into() };
        let big = if first { theme::good() } else { theme::accent() };
        text(p, c.min + Vec2::new(0.0, 45.0), Align2::LEFT_CENTER, &rate, theme::font_mono(30.0), big, c.width());
        caps(p, c.min + Vec2::new(0.0, 71.0), Align2::LEFT_CENTER, "aUEC / h", 12.5, theme::muted());
        for (n, (cap, value, v, low)) in all[i].iter().enumerate() {
            let y = c.top() + 98.0 + n as f32 * 27.0;
            // The best of the line, when there is something to compare with.
            let rivals: Vec<f64> = all.iter().filter_map(|l| l[n].2).collect();
            let best = rivals.len() > 1
                && v.is_some_and(|v| rivals.iter().all(|x| if *low { v <= *x } else { v >= *x }) && rivals.iter().any(|x| *x != v));
            let ink = if best { theme::good() } else { theme::text() };
            let t = text(p, Pos2::new(c.right(), y), Align2::RIGHT_CENTER, value, theme::font_mono(15.0), ink, c.width() * 0.6);
            text(p, Pos2::new(c.left(), y), Align2::LEFT_CENTER, cap, theme::font_body(15.0), theme::muted(), t.left() - c.left() - 6.0);
        }
    }
}

/// One sentence: the best rate, and by how much.
fn verdict(shown: &[&ContractKind]) -> String {
    let mut paid: Vec<_> = shown.iter().filter(|k| k.paid > 0).collect();
    paid.sort_by(|a, b| b.per_hour().total_cmp(&a.per_hour()));
    let [first, second, ..] = paid[..] else { return String::new() };
    let mut out = if second.per_hour() > 0.0 {
        let more = (first.per_hour() / second.per_hour() - 1.0) * 100.0;
        trf!("{} rapporte {more:.0} % de plus par heure que {}.", "{} pays {more:.0} % more per hour than {}.", name(first), name(second))
    } else {
        trf!("{} rapporte le plus par heure.", "{} pays the most per hour.", name(first))
    };
    if first.paid < FEW || second.paid < FEW {
        out += " ";
        out += tr("À confirmer : trop peu de contrats faits.");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(key: &str, paid: u32, pay: i64, time: f64) -> ContractKind {
        ContractKind { key: key.into(), name: key.into(), runs: paid.max(1), paid, pay, paid_time_s: time, ..Default::default() }
    }

    #[test]
    fn ranking_puts_unpaid_kinds_last() {
        let kinds = vec![kind("none", 0, 0, 0.0), kind("slow", 4, 80_000, 7200.0), kind("fast", 4, 20_000, 1200.0)];
        let order = |m| ranked(kinds.clone(), m).iter().map(|k| k.key.clone()).collect::<Vec<_>>();
        assert_eq!(order(0), ["fast", "slow", "none"]);
        assert_eq!(order(1), ["slow", "fast", "none"]);
        assert_eq!(order(DURATION), ["fast", "slow", "none"]);
    }

    #[test]
    fn verdict_says_when_the_data_is_thin() {
        let (a, b) = (kind("A", 4, 60_000, 3600.0), kind("B", 4, 40_000, 3600.0));
        assert_eq!(verdict(&[&b, &a]), "A rapporte 50 % de plus par heure que B.");
        assert!(verdict(&[&kind("C", 1, 9_000, 600.0), &b]).contains("À confirmer"));
        assert_eq!(verdict(&[&a]), "");
    }
}
