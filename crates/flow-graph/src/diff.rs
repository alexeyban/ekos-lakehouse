//! What a commit changes in the graph (RFC 0312 §3, `ekos-flow graph diff`).

use crate::{Asset, Graph};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<Changed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub key: String,
    /// One line per difference: `needs + x`, `needs - y`, `mode: full → incremental`.
    pub what: Vec<String>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

pub fn diff(a: &Graph, b: &Graph) -> Diff {
    let mut d = Diff::default();
    for k in b.assets.keys().filter(|k| !a.assets.contains_key(*k)) {
        d.added.push(k.clone());
    }
    for k in a.assets.keys().filter(|k| !b.assets.contains_key(*k)) {
        d.removed.push(k.clone());
    }
    for (k, x) in &a.assets {
        if let Some(y) = b.assets.get(k) {
            let what = changes(x, y);
            if !what.is_empty() {
                d.changed.push(Changed {
                    key: k.clone(),
                    what,
                });
            }
        }
    }
    d
}

fn changes(x: &Asset, y: &Asset) -> Vec<String> {
    let mut w = Vec::new();
    if x.kind != y.kind {
        w.push(format!("kind: {:?} → {:?}", x.kind, y.kind));
    }
    if x.step != y.step {
        w.push(format!("step: {} → {}", x.step, y.step));
    }
    if x.idempotent != y.idempotent {
        w.push(format!("idempotent: {} → {}", x.idempotent, y.idempotent));
    }
    for n in y.needs.difference(&x.needs) {
        w.push(format!("needs + {n}"));
    }
    for n in x.needs.difference(&y.needs) {
        w.push(format!("needs - {n}"));
    }
    let keys: BTreeSet<&String> = x.detail.keys().chain(y.detail.keys()).collect();
    for k in keys {
        let (p, q) = (x.detail.get(k), y.detail.get(k));
        if p != q {
            w.push(format!(
                "{k}: {} → {}",
                p.map_or("-", |s| s),
                q.map_or("-", |s| s)
            ));
        }
    }
    w
}
