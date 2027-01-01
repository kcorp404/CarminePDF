//! A smaller, explicit release contract for Carmine's offline desktop app.
//! The inherited Acrobat checklist remains an inventory, not a release denominator.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::gates::root;

#[derive(Deserialize)]
struct Scope {
    version: u32,
    required: Vec<Group>,
    eliminated: Vec<Group>,
    gate: Vec<Gate>,
}

#[derive(Deserialize)]
struct Group {
    reason: String,
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct Gate {
    id: String,
    status: String,
    evidence: String,
}

#[derive(Deserialize)]
struct Inventory {
    #[serde(rename = "feature")]
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    id: String,
    status: String,
}

pub fn run(args: &[String]) -> Result<()> {
    let repo = root();
    let manifest_path = repo.join("parity/carmine-v1.toml");
    let inventory_path = repo.join("parity/acrobat-features.toml");
    let manifest: Scope = toml::from_str(&std::fs::read_to_string(&manifest_path).with_context(|| format!("reading {}", manifest_path.display()))?)?;
    let inventory: Inventory =
        toml::from_str(&std::fs::read_to_string(&inventory_path).with_context(|| format!("reading {}", inventory_path.display()))?)?;
    if manifest.version != 1 {
        bail!("unsupported Carmine scope version {}", manifest.version);
    }
    let features: HashMap<&str, &str> = inventory.features.iter().map(|f| (f.id.as_str(), f.status.as_str())).collect();
    let mut selected = HashSet::new();
    let mut shipped = 0;
    let mut incomplete = Vec::new();
    for group in &manifest.required {
        if group.reason.trim().is_empty() || group.ids.is_empty() {
            bail!("a required group needs a reason and at least one feature id");
        }
        for id in &group.ids {
            if !selected.insert(id.as_str()) {
                bail!("Carmine scope repeats {id}");
            }
            match features.get(id.as_str()) {
                Some(&"shipped") => shipped += 1,
                Some(&"partial" | &"planned") => incomplete.push(format!("{id}: {}", features[id.as_str()])),
                Some(&"na") => bail!("{id} is not available in the inventory"),
                Some(status) => bail!("{id} has unknown status {status}"),
                None => bail!("Carmine scope references unknown feature {id}"),
            }
        }
    }
    if selected.is_empty() {
        bail!("Carmine scope has no required features");
    }
    let required_count = selected.len();
    let outside_scope = features.len().saturating_sub(required_count);
    let mut eliminated = HashSet::new();
    for group in &manifest.eliminated {
        if group.reason.trim().is_empty() || group.ids.is_empty() {
            bail!("an eliminated group needs a reason and at least one feature id");
        }
        for id in &group.ids {
            if selected.contains(id.as_str()) || !eliminated.insert(id.as_str()) {
                bail!("{id} is duplicated or both required and eliminated");
            }
            if !features.contains_key(id.as_str()) {
                bail!("eliminated feature {id} is absent from the inventory");
            }
        }
    }
    let mut pending_gates = Vec::new();
    let mut gate_ids = HashSet::new();
    for gate in &manifest.gate {
        if gate.id.trim().is_empty() || gate.evidence.trim().is_empty() || !gate_ids.insert(gate.id.as_str()) {
            bail!("each release gate needs a unique id and an evidence note");
        }
        match gate.status.as_str() {
            "verified" => {}
            "pending" => pending_gates.push(gate.id.as_str()),
            _ => bail!("{} has unknown gate status {}", gate.id, gate.status),
        }
    }
    if gate_ids.is_empty() {
        bail!("Carmine scope needs release gates");
    }
    let pct = 100.0 * shipped as f64 / required_count as f64;
    if args.iter().any(|a| a == "--json") {
        let output = serde_json::json!({
            "required": required_count,
            "shipped": shipped,
            "completion_percent": pct,
            "outside_scope_inventory_entries": outside_scope,
            "eliminated_requirements": eliminated.len(),
            "incomplete": incomplete,
            "pending_gates": pending_gates,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Carmine desktop scope: {shipped}/{required_count} requirements shipped ({pct:.1}%)");
        println!("{outside_scope} inherited inventory entries are outside the release contract");
        println!("{} of those requirements have explicit elimination decisions", eliminated.len());
        for item in &incomplete {
            println!("  incomplete: {item}");
        }
        for id in &pending_gates {
            println!("  pending gate: {id}");
        }
    }
    if args.iter().any(|a| a == "--require-complete") && (!incomplete.is_empty() || !pending_gates.is_empty()) {
        bail!("Carmine has {} incomplete requirements and {} pending release gates", incomplete.len(), pending_gates.len());
    }
    Ok(())
}
