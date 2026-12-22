//! What a paired screen shows, as JSON: the hub pages with ready-made texts and colors.

use egui::Color32;
use sc_core::checklist::Checklists;
use sc_core::hub::{HubContext, HubItem, HubModule, HubPage, Screen};
use sc_core::i18n::{self, tr};
use sc_core::{AlertSeverity, History, TelemetryState};
use sc_proto::QuantumTravelState;
use serde_json::{json, Value};

use crate::pages::actions::ActionsUi;
use crate::pages::earnings::GoalView;
use crate::pages::edge_hud::{countdown, distance_parts, ratio_of, speed_parts};
use crate::pages::hub::{eta_text, system_cells};
use crate::pages::session::signed_short;
use crate::{data, fmt, theme};

/// Points of a chart sent to the screens.
const SPARK_POINTS: usize = 60;

pub struct Input<'a> {
    pub state: &'a TelemetryState,
    pub pages: &'a [HubPage],
    pub screens: &'a [Screen],
    pub lists: &'a Checklists,
    pub actions: &'a ActionsUi,
    pub goal: &'a GoalView,
    pub context: Option<HubContext>,
    /// Text and color.
    pub status: (&'static str, Color32),
    /// Actions allowed from the screens.
    pub allow_actions: bool,
    pub show_alerts: bool,
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn build(d: &Input) -> Value {
    let critical = |s| if s == AlertSeverity::Critical { theme::bad() } else { theme::warn() };
    let alerts: Vec<Value> = d
        .state
        .alerts
        .active()
        .iter()
        .filter(|a| d.show_alerts && !a.acknowledged)
        .map(|a| json!([a.kind.title(), a.detail, hex(critical(a.kind.severity()))]))
        .collect();
    let pages: Vec<Value> = d
        .pages
        .iter()
        .map(|p| {
            let name = if p.name.trim().is_empty() { "—" } else { p.name.as_str() };
            json!({ "id": p.id, "name": name, "items": p.items.iter().map(|i| item(i, d)).collect::<Vec<_>>() })
        })
        .collect();
    // Screens that keep one page: position of that page.
    let fixed: serde_json::Map<String, Value> = d
        .screens
        .iter()
        .filter_map(|s| Some((s.id.clone(), d.pages.iter().position(|p| s.page != 0 && p.id == s.page)?.into())))
        .collect();
    json!({
        "fixed": fixed,
        "words": { "fixed": tr("Page fixe"), "free": tr("Page libre") },
        "lang": if i18n::is_en() { "en" } else { "fr" },
        "colors": {
            "bg": hex(theme::bg_deep()),
            "primary": hex(theme::primary()),
            "accent": hex(theme::accent()),
            "text": hex(theme::text()),
            "bright": hex(theme::text_bright()),
            "muted": hex(theme::muted()),
            "line": hex(theme::line()),
        },
        "status": [d.status.0, hex(d.status.1)],
        "auto": d.context.and_then(|c| c.page(d.pages)),
        "alerts": alerts,
        "pages": pages,
    })
}

fn item(i: &HubItem, d: &Input) -> Value {
    let mut v = match &i.module {
        HubModule::Action(id) => {
            let k = d.actions.key_view(id);
            json!({
                "t": "act", "id": id, "label": k.label, "c": hex(k.color), "danger": k.danger,
                "on": k.known && d.allow_actions && !k.busy,
                "state": [k.state.0, hex(k.state.1)],
            })
        }
        HubModule::Checklist(name) => checklist(name, d.lists),
        m => info(m, d),
    };
    v["w"] = i.w.into();
    v["h"] = i.h.into();
    v
}

fn checklist(name: &str, lists: &Checklists) -> Value {
    let found = lists.lists.iter().enumerate().find(|(_, l)| name.is_empty() || l.name == name);
    let c = hex(theme::good());
    let Some((n, l)) = found else {
        return json!({ "t": "chk", "title": "Checklist", "c": c, "empty": tr("Aucune checklist"), "steps": [] });
    };
    let next = l.next();
    let steps: Vec<Value> = l.steps.iter().enumerate().map(|(i, s)| json!([s.label(), s.done, next == Some(i)])).collect();
    json!({
        "t": "chk", "list": n, "title": format!("{} · {}/{}", l.name, l.done(), l.steps.len()), "c": c,
        "steps": steps, "start": crate::pages::checklists::start_label(l).0,
    })
}

/// Values between 0 and 1, thinned out.
fn spark(h: &History) -> Vec<f64> {
    let pts = h.as_vec();
    let Some((lo, hi)) = h.min_max() else { return Vec::new() };
    let span = (hi - lo).max(1.0);
    let step = pts.len().div_ceil(SPARK_POINTS).max(1);
    pts.iter().step_by(step).map(|p| ((p[1] - lo) / span * 1000.0).round() / 1000.0).collect()
}

fn info(m: &HubModule, d: &Input) -> Value {
    let accent = hex(module_color(m));
    let mut v = body(m, d).unwrap_or_else(|why| json!({ "empty": why }));
    v["t"] = "info".into();
    v["title"] = m.title().into();
    v["c"] = accent.into();
    v
}

/// Color of the title line of a module.
pub fn module_color(m: &HubModule) -> Color32 {
    match m {
        HubModule::Economy | HubModule::Goal | HubModule::Contract => theme::accent(),
        HubModule::Defense => theme::shield(),
        HubModule::Quantum => theme::violet(),
        HubModule::Vitals => theme::good(),
        HubModule::Alerts => theme::bad(),
        _ => theme::primary(),
    }
}

fn bar(cap: &str, r: Option<f32>, c: Option<Color32>) -> Value {
    let color = r.map_or(theme::muted(), |r| c.unwrap_or_else(|| theme::ratio_color(r)));
    let text = r.map_or("—".into(), |r| format!("{:.0} %", r * 100.0));
    json!([cap, text, r.unwrap_or(0.0), hex(color)])
}

fn body(m: &HubModule, d: &Input) -> Result<Value, &'static str> {
    let s = d.state;
    let ship = || data::vehicle(s).ok_or(tr("Pas de véhicule"));
    let inst = || ship().and_then(|_| data::instruments(s).ok_or(tr("Indisponible")));
    let bright = hex(theme::text_bright());
    Ok(match m {
        HubModule::Speed => {
            let i = inst()?;
            let (v, u) = speed_parts(i.speed);
            let g = i.g_meter.as_ref().map_or("—".into(), |g| format!("{:.1} g", g.current));
            json!({
                "big": [v, u, bright], "rows": [["G", g, hex(theme::accent())]],
                "bars": [bar("Boost", i.boost.as_ref().map(|b| b.reserves), Some(theme::accent()))],
                "spark": spark(&s.speed),
            })
        }
        HubModule::Altitude => {
            let i = inst()?;
            let (v, u) = distance_parts(f64::from(i.altitude.unwrap_or(i.radar_altitude)));
            json!({
                "big": [v, u, bright],
                "rows": [
                    [tr("Altitude radar"), fmt::fmt_distance(i.radar_altitude.into())],
                    [tr("Vitesse verticale"), format!("{:+.0} m/s", i.vertical_speed_indicator)],
                ],
                "spark": spark(&s.altitude),
            })
        }
        HubModule::Defense => {
            let v = ship()?;
            let shields = v.shields.as_ref().map(|x| x.level);
            let c = if shields.is_some_and(|x| x < 0.25) { theme::bad() } else { theme::shield() };
            json!({ "bars": [bar(tr("Boucliers"), shields, Some(c)), bar(tr("Coque"), v.health, None)], "spark": spark(&s.shields) })
        }
        HubModule::Fuel => {
            let i = inst()?;
            json!({ "bars": [
                bar(tr("Hydrogène"), Some(i.hydrogen_fuel), None),
                bar(tr("Carburant QT"), i.quantum_fuel, None),
                bar("Boost", i.boost.as_ref().map(|b| b.reserves), Some(theme::accent())),
            ] })
        }
        HubModule::Systems => {
            let (cells, mode, color) = system_cells(ship()?);
            let rows: Vec<Value> = cells.iter().map(|(cap, c)| json!([cap, "●", hex(*c)])).collect();
            json!({ "lines": [[mode, hex(color)]], "rows": rows })
        }
        HubModule::Quantum => {
            let q = ship()?.quantum_travel.as_ref().ok_or(tr("Pas de moteur quantique"))?;
            let dest = q.destination.as_ref().map(data::location_name).unwrap_or(tr("Aucune destination"));
            let ratio = match (s.qt_distance_m, q.remaining_distance_m) {
                (Some(all), Some(left)) if q.state == QuantumTravelState::Traveling as i32 && all > 0.0 => (1.0 - left / all) as f32,
                _ => q.spool_ratio,
            };
            let eta = q.eta_seconds.filter(|e| e.is_finite() && *e >= 0.0).map_or("—".into(), |e| countdown(e.round() as i64));
            json!({
                "lines": [[dest, bright, true]],
                "bars": [bar(fmt::label_quantum(q.state), Some(ratio), Some(theme::violet()))],
                "rows": [
                    [tr("Arrivée"), eta, bright],
                    [tr("Distance restante"), q.remaining_distance_m.map_or("—".into(), fmt::fmt_distance)],
                ],
            })
        }
        HubModule::Vitals => {
            let v = data::actor(s).and_then(|a| a.vitals.as_ref()).ok_or(tr("Aucun personnage"))?;
            let pct = |g| ratio_of(g).map_or("—".to_string(), |x| format!("{:.0} %", x * 100.0));
            json!({
                "bars": [bar(tr("Santé"), ratio_of(v.health.as_ref()), None), bar(tr("Oxygène"), ratio_of(v.oxygen.as_ref()), Some(theme::shield()))],
                "rows": [
                    [tr("Pouls"), format!("{:.0} bpm", v.heart_rate), hex(theme::good())],
                    [tr("Faim"), pct(v.hunger.as_ref())],
                    [tr("Soif"), pct(v.thirst.as_ref())],
                ],
            })
        }
        HubModule::Location => {
            let l = data::location(s).ok_or(tr("Position inconnue"))?;
            let here = l.hierarchy.last().map(data::location_name).unwrap_or("—");
            let jur = l.jurisdiction.as_ref().map(data::location_name).unwrap_or(tr("Hors juridiction"));
            let (zone, c) = if l.armistice_zone { (tr("Zone armistice"), theme::good()) } else { (tr("Zone libre"), theme::muted()) };
            json!({ "lines": [[here, hex(theme::primary()), true], [data::breadcrumb(l), hex(theme::muted())], [jur], [zone, hex(c)]] })
        }
        HubModule::Contract => {
            let k = data::contract_details(s).filter(|_| data::contract(s).is_some()).ok_or(tr("Aucun contrat suivi"))?;
            let total = k.objectives_total.max(1);
            let mut rows = Vec::new();
            if let Some(end) = k.ends_at_unix_ms {
                let secs = data::ms_until(end) / 1000;
                let c = if secs < 300 { theme::bad() } else if secs < 900 { theme::warn() } else { theme::text_bright() };
                rows.push(json!([tr("Temps restant"), countdown(secs), hex(c)]));
            }
            let objective = k.current_objective.as_ref().map(|o| o.text.as_str()).unwrap_or("—");
            let done = format!("{} / {total}", k.objectives_completed);
            json!({
                "lines": [[k.title, bright, true], [objective]],
                "bars": [[tr("Objectifs"), done, k.objectives_completed as f32 / total as f32, hex(theme::accent())]],
                "rows": rows,
            })
        }
        HubModule::Economy => {
            let bal = data::actor_state(s).map_or("—".into(), |a| fmt::group_digits(a.uec_balance));
            let x = &s.session;
            let c = if x.uec_delta < 0 { theme::bad() } else { theme::good() };
            json!({
                "big": [bal, "aUEC", hex(theme::accent())],
                "rows": [[tr("Gain session"), signed_short(x.uec_delta), hex(c)], [tr("aUEC / heure"), fmt::group_digits(x.uec_per_hour as i64)]],
                "spark": spark(&s.uec),
            })
        }
        HubModule::Goal => {
            let g = d.goal;
            if g.goal <= 0 {
                return Err(tr("Fixez un objectif dans Gains"));
            }
            let bal = g.balance.unwrap_or(0);
            let name = if g.name.is_empty() { tr("Objectif") } else { &g.name };
            json!({
                "lines": [[name, bright, true]],
                "bars": [bar(tr("Objectif"), Some((bal as f32 / g.goal as f32).clamp(0.0, 1.0)), Some(theme::accent()))],
                "rows": [[tr("Reste"), fmt::group_digits((g.goal - bal).max(0))], [tr("Temps estimé"), eta_text(g.eta_s()), hex(theme::good())]],
            })
        }
        HubModule::Session => {
            let x = &s.session;
            json!({ "rows": [
                [tr("Durée"), countdown(x.started.map_or(0, |t| t.elapsed().as_secs() as i64)), bright],
                ["Distance", fmt::fmt_distance(x.distance_flown_m)],
                [tr("Sauts QT"), x.quantum_jumps.to_string()],
                [tr("Contrats"), x.contracts_completed.to_string()],
                [tr("Morts"), x.deaths.to_string()],
                [tr("Lieux visités"), x.locations_visited.len().to_string()],
            ] })
        }
        HubModule::Alerts => {
            let list = s.alerts.active();
            if list.is_empty() {
                return Err(tr("Aucune alerte en cours"));
            }
            let rows: Vec<Value> = list
                .iter()
                .map(|a| {
                    let c = if a.kind.severity() == AlertSeverity::Critical { theme::bad() } else { theme::warn() };
                    json!([a.kind.title(), if a.detail.is_empty() { "!" } else { &a.detail }, hex(c)])
                })
                .collect();
            json!({ "rows": rows })
        }
        HubModule::Events => {
            if s.events.is_empty() {
                return Err(tr("Aucun événement"));
            }
            let lines: Vec<Value> = s
                .events
                .iter()
                .rev()
                .take(16)
                .map(|e| json!([format!("{}  {}", e.at.format("%H:%M"), e.message), hex(theme::text())]))
                .collect();
            json!({ "lines": lines })
        }
        HubModule::Performance => {
            let g = data::debug(s).ok_or(tr("PAS DE DONNÉES"))?;
            let c = if g.fps < 30.0 { theme::bad() } else if g.fps < 60.0 { theme::warn() } else { theme::good() };
            let mut rows = vec![json!([tr("Images / s"), format!("{:.0}", g.fps), hex(c)])];
            if let Some(n) = &g.network {
                rows.push(json!(["Ping", format!("{:.0} ms", n.ping_ms)]));
            }
            json!({ "rows": rows, "spark": spark(&s.fps) })
        }
        HubModule::Clock => json!({ "big": [chrono::Local::now().format("%H:%M").to_string(), "", bright] }),
        HubModule::Checklist(_) | HubModule::Action(_) => json!({}),
    })
}
