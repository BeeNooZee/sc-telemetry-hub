//! Comparison of finished contracts: what each kind really pays for the time it takes.

use std::collections::HashMap;

use chrono::{DateTime, Local};

use crate::ContractRecord;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GroupBy {
    #[default]
    Contract,
    Giver,
}

/// All the runs of one kind of contract. Rates only use the runs whose payout was seen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContractKind {
    pub key: String,
    /// Latest title or giver; empty when the giver is unknown.
    pub name: String,
    pub runs: u32,
    pub paid: u32,
    pub pay: i64,
    pub paid_time_s: f64,
    pub best: i64,
    pub worst: i64,
    pub last: Option<DateTime<Local>>,
}

impl ContractKind {
    pub fn average(&self) -> i64 {
        self.pay / i64::from(self.paid.max(1))
    }

    pub fn average_time_s(&self) -> f64 {
        self.paid_time_s / f64::from(self.paid.max(1))
    }

    pub fn per_hour(&self) -> f64 {
        if self.paid == 0 { 0.0 } else { self.pay as f64 / (self.paid_time_s.max(60.0) / 3600.0) }
    }
}

/// Kinds of contracts since a date, best rate first. Records saved before the game id was kept
/// join the ones that have the same title.
pub fn compare<'a>(
    records: impl IntoIterator<Item = &'a ContractRecord>,
    by: GroupBy,
    since: Option<DateTime<Local>>,
) -> Vec<ContractKind> {
    let records: Vec<&ContractRecord> = records.into_iter().collect();
    let ids: HashMap<&str, &str> =
        records.iter().filter(|r| !r.contract_id.is_empty()).map(|r| (r.title.as_str(), r.contract_id.as_str())).collect();
    let mut kinds: HashMap<&str, ContractKind> = HashMap::new();
    for r in records.iter().filter(|r| since.is_none_or(|d| r.at.is_some_and(|at| at >= d))) {
        let (key, name) = match by {
            GroupBy::Giver => (r.giver.as_str(), &r.giver),
            GroupBy::Contract if !r.contract_id.is_empty() => (r.contract_id.as_str(), &r.title),
            GroupBy::Contract => (ids.get(r.title.as_str()).copied().unwrap_or(&r.title), &r.title),
        };
        let k = kinds.entry(key).or_insert_with(|| ContractKind { key: key.to_string(), ..Default::default() });
        k.runs += 1;
        if k.name.is_empty() || r.at >= k.last {
            k.name.clone_from(name);
        }
        k.last = k.last.max(r.at);
        if let Some(pay) = r.payout {
            k.best = if k.paid == 0 { pay } else { k.best.max(pay) };
            k.worst = if k.paid == 0 { pay } else { k.worst.min(pay) };
            k.paid += 1;
            k.pay += pay;
            k.paid_time_s += r.duration_s;
        }
    }
    let mut out: Vec<_> = kinds.into_values().collect();
    out.sort_by(|a, b| b.per_hour().total_cmp(&a.per_hour()).then_with(|| a.key.cmp(&b.key)));
    out
}
