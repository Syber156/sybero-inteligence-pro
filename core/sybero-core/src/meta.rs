//! Meta Engine: estatísticas competitivas importadas (manual ou fonte autorizada), separadas por formato/regulamento/período.
//! Nenhuma estatística é gerada pelo aplicativo; sem dados, o sistema informa ausência.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::data::{to_id, Dataset};
use crate::model::Format;
use crate::model::Stats;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetaInfo {
    pub schema_version: u32,
    pub source: String,
    pub source_url: Option<String>,
    pub collected_at: String,
    pub format: Format,
    pub regulation: String,
    pub period: String,
    pub rating_bracket: Option<String>,
    pub sample_size: Option<u64>,
    /// "verified" | "community" | "manual_import" | "fixture"
    pub quality: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MetaEntry {
    pub usage: f32,
    pub win_rate: Option<f32>,
    #[serde(default)]
    pub moves: Vec<(String, f32)>,
    #[serde(default)]
    pub items: Vec<(String, f32)>,
    #[serde(default)]
    pub abilities: Vec<(String, f32)>,
    #[serde(default)]
    pub natures: Vec<(String, f32)>,
    #[serde(default)]
    pub spreads: Vec<(Stats, f32)>,
    #[serde(default)]
    pub teammates: Vec<(String, f32)>,
    #[serde(default)]
    pub lead_rate: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetaDataset {
    pub meta: MetaInfo,
    pub pokemon: HashMap<String, MetaEntry>,
    #[serde(default)]
    pub archetypes: Vec<Archetype>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Archetype {
    pub id: String,
    pub name: String,
    pub share: Option<f32>,
    pub core: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetaIssue {
    pub species: String,
    pub problem: String,
}

impl MetaDataset {
    pub fn from_json(s: &str) -> Result<MetaDataset, String> {
        let mut m: MetaDataset = serde_json::from_str(s).map_err(|e| format!("meta inválido: {e}"))?;
        m.pokemon = m
            .pokemon
            .into_iter()
            .map(|(k, mut v)| {
                v.moves.iter_mut().for_each(|x| x.0 = to_id(&x.0));
                v.items.iter_mut().for_each(|x| x.0 = to_id(&x.0));
                v.abilities.iter_mut().for_each(|x| x.0 = to_id(&x.0));
                v.natures.iter_mut().for_each(|x| x.0 = to_id(&x.0));
                (to_id(&k), v)
            })
            .collect();
        Ok(m)
    }
    pub fn entry(&self, species: &str) -> Option<&MetaEntry> {
        self.pokemon.get(&to_id(species))
    }

    /// Valida contra o dataset: espécies, golpes e itens precisam existir; frequências em [0, 1].
    pub fn validate(&self, ds: &Dataset) -> Vec<MetaIssue> {
        let mut out = Vec::new();
        for (sp, e) in &self.pokemon {
            let issue = |p: String| MetaIssue { species: sp.clone(), problem: p };
            if ds.species(sp).is_none() {
                out.push(issue("espécie inexistente no dataset".into()));
                continue;
            }
            if !(0.0..=1.0).contains(&e.usage) {
                out.push(issue(format!("uso fora de [0,1]: {}", e.usage)));
            }
            for (m, _) in &e.moves {
                if !ds.can_learn(sp, m) {
                    out.push(issue(format!("golpe ilegal/inexistente: {m}")));
                }
            }
            for (i, _) in &e.items {
                if ds.item(i).is_none() {
                    out.push(issue(format!("item inexistente: {i}")));
                }
            }
        }
        out
    }

    /// Ranking de ameaças por uso.
    pub fn top(&self, n: usize) -> Vec<(String, f32)> {
        let mut v: Vec<(String, f32)> = self.pokemon.iter().map(|(k, e)| (k.clone(), e.usage)).collect();
        v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

/// Armazena metas por (formato, regulamento, período) sem misturá-los.
#[derive(Debug, Default, Clone)]
pub struct MetaStore {
    sets: Vec<MetaDataset>,
}

impl MetaStore {
    pub fn insert(&mut self, m: MetaDataset) {
        self.sets.retain(|x| !(x.meta.format == m.meta.format && x.meta.regulation == m.meta.regulation && x.meta.period == m.meta.period));
        self.sets.push(m);
    }
    pub fn get(&self, format: Format, regulation: &str) -> Option<&MetaDataset> {
        self.sets.iter().filter(|m| m.meta.format == format && m.meta.regulation == regulation).max_by(|a, b| a.meta.period.cmp(&b.meta.period))
    }
    pub fn list(&self) -> Vec<&MetaInfo> {
        self.sets.iter().map(|m| &m.meta).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::fixtures::dataset;
    const FIXTURE: &str = r#"{"meta":{"schema_version":1,"source":"FIXTURE DE TESTE — não é dado real","source_url":null,"collected_at":"2026-01-01","format":"doubles","regulation":"champions","period":"2026-01","rating_bracket":null,"sample_size":null,"quality":"fixture"},
      "pokemon":{"Incineroar":{"usage":0.5,"win_rate":null,"moves":[["Fake Out",0.9],["Flare Blitz",0.8],["Fly",0.1]],"items":[["Sitrus Berry",1.0]]}}}"#;

    #[test]
    fn parse_validate_and_separate_formats() {
        let ds = dataset();
        let m = MetaDataset::from_json(FIXTURE).unwrap();
        assert!(m.entry("incineroar").is_some());
        let issues = m.validate(ds);
        assert!(issues.iter().any(|i| i.problem.contains("fly")), "golpe ilegal detectado: {issues:?}");
        let mut store = MetaStore::default();
        store.insert(m.clone());
        assert!(store.get(Format::Doubles, "champions").is_some());
        assert!(store.get(Format::Singles, "champions").is_none(), "formatos não se misturam");
    }
}
