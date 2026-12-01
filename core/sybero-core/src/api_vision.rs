//! API de visão (submódulo de `api`): layouts, análise de imagens/sequências, aprendizado de templates,
//! texto de batalha e aplicação na sessão. Captura ao vivo só com autorização explícita do usuário.
//! Desenvolvido por Marcelo de Oliveira Lima

use super::Engine;
use crate::vision::{self, Frame, Layout, Rect, Region, RegionKind, SequenceAnalyzer, TemplateLibrary, TextPatterns, Translations};
use serde_json::{json, Value};

const K_LAYOUTS: &str = "vision.layouts";
const K_LIBRARY: &str = "vision.library";
const K_TRANSLATIONS: &str = "vision.translations";
const K_PATTERNS: &str = "vision.patterns";

fn de<T: for<'de> serde::Deserialize<'de>>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("parâmetros inválidos: {e}"))
}

/// Modelo NÃO calibrado: posições genéricas apenas para o usuário ajustar sobre uma captura real.
pub fn layout_template(slots: usize, aspect: f32, language: &str) -> Layout {
    let mut regions = Vec::new();
    for i in 0..slots {
        let dx = i as f32 * 0.22;
        regions.push(Region { id: format!("opp{i}.name"), kind: RegionKind::Text, rect: Rect { x: 0.52 + dx * 0.9, y: 0.04, w: 0.18, h: 0.04 } });
        regions.push(Region { id: format!("opp{i}.hp"), kind: RegionKind::HpBar, rect: Rect { x: 0.52 + dx * 0.9, y: 0.09, w: 0.18, h: 0.015 } });
        regions.push(Region { id: format!("opp{i}.sprite"), kind: RegionKind::Sprite, rect: Rect { x: 0.55 + dx * 0.9, y: 0.15, w: 0.14, h: 0.25 } });
        regions.push(Region { id: format!("me{i}.name"), kind: RegionKind::Text, rect: Rect { x: 0.04 + dx, y: 0.70, w: 0.18, h: 0.04 } });
        regions.push(Region { id: format!("me{i}.hp"), kind: RegionKind::HpBar, rect: Rect { x: 0.04 + dx, y: 0.75, w: 0.18, h: 0.015 } });
        regions.push(Region { id: format!("me{i}.sprite"), kind: RegionKind::Sprite, rect: Rect { x: 0.06 + dx, y: 0.42, w: 0.14, h: 0.25 } });
    }
    regions.push(Region { id: "text".into(), kind: RegionKind::Text, rect: Rect { x: 0.05, y: 0.82, w: 0.90, h: 0.12 } });
    regions.push(Region { id: "field.weather".into(), kind: RegionKind::Icon, rect: Rect { x: 0.01, y: 0.01, w: 0.05, h: 0.08 } });
    Layout {
        id: format!("layout-{}x-{}", slots, (aspect * 1000.0) as u32),
        name: format!("Modelo {} ({:.2}:1) — calibrar", if slots == 2 { "Doubles" } else { "Singles" }, aspect),
        aspect,
        language: language.into(),
        validation: "uncalibrated".into(),
        regions,
    }
}

impl Engine {
    fn setting_json(&self, k: &str) -> Value {
        self.db().setting_get(k).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
    }
    fn set_setting_json(&self, k: &str, v: &Value) -> Result<(), String> {
        self.db().setting_set(k, &v.to_string()).map_err(|e| e.to_string())
    }

    fn layouts(&self) -> Vec<Layout> {
        serde_json::from_value(self.setting_json(K_LAYOUTS)).unwrap_or_default()
    }
    fn layout(&self, id: &str) -> Result<Layout, String> {
        self.layouts().into_iter().find(|l| l.id == id).ok_or_else(|| format!("layout '{id}' não encontrado"))
    }
    fn library(&self) -> TemplateLibrary {
        let mut g = self.vision_lib.lock().unwrap_or_else(|p| p.into_inner());
        if g.is_none() {
            *g = Some(serde_json::from_value(self.setting_json(K_LIBRARY)).unwrap_or_default());
        }
        g.clone().unwrap_or_default()
    }
    fn save_library(&self, lib: TemplateLibrary) -> Result<(), String> {
        self.set_setting_json(K_LIBRARY, &serde_json::to_value(&lib).map_err(|e| e.to_string())?)?;
        *self.vision_lib.lock().unwrap_or_else(|p| p.into_inner()) = Some(lib);
        Ok(())
    }
    fn translations(&self) -> Option<Translations> {
        serde_json::from_value(self.setting_json(K_TRANSLATIONS)).ok()
    }
    fn patterns(&self) -> TextPatterns {
        serde_json::from_value(self.setting_json(K_PATTERNS)).unwrap_or_else(|_| TextPatterns::builtin_en())
    }
    fn live_authorized(&self) -> bool {
        self.db().setting_get("live_assist_authorized").ok().flatten().as_deref() == Some("true")
    }

    /// Analisa um frame já decodificado. `live=true` exige autorização de assistência ao vivo.
    pub fn vision_frame(&self, frame: Frame, params: &Value, live: bool) -> Result<Value, String> {
        if live && !self.live_authorized() {
            return Err("Captura ao vivo desabilitada: habilite somente em ambiente autorizado (Configurações › Conformidade)".into());
        }
        let layout = self.layout(params.get("layout_id").and_then(|x| x.as_str()).ok_or("layout_id ausente")?)?;
        let lib = self.library();
        let reading = if live || params.get("sequence").and_then(|x| x.as_bool()).unwrap_or(false) {
            let mut g = self.vision_seq.lock().unwrap_or_else(|p| p.into_inner());
            let seq = g.get_or_insert_with(SequenceAnalyzer::default);
            match seq.push(&frame, &layout, &lib) {
                Some(r) => r,
                None => return Ok(json!({"skipped": true, "processed": seq.processed, "skipped_total": seq.skipped})),
            }
        } else {
            vision::analyze_frame(&frame, &layout, &lib)
        };
        *self.last_frame.lock().unwrap_or_else(|p| p.into_inner()) = Some(frame);
        Ok(json!({"skipped": false, "reading": reading}))
    }

    pub(super) fn vision_dispatch(&self, m: &str, v: &Value) -> Result<Value, String> {
        let ds = self.dataset();
        Ok(match m {
            "vision.layouts.list" => json!(self.layouts()),
            "vision.layout.template" => {
                let slots = if v.get("format").and_then(|x| x.as_str()) == Some("singles") { 1 } else { 2 };
                json!(layout_template(
                    slots,
                    v.get("aspect").and_then(|x| x.as_f64()).unwrap_or(16.0 / 9.0) as f32,
                    v.get("language").and_then(|x| x.as_str()).unwrap_or("en")
                ))
            }
            "vision.layout.save" => {
                let l: Layout = de(&v["layout"])?;
                let problems = l.validate();
                if !problems.is_empty() {
                    return Err(problems.join("; "));
                }
                let mut all = self.layouts();
                all.retain(|x| x.id != l.id);
                all.push(l);
                self.set_setting_json(K_LAYOUTS, &json!(all))?;
                json!(true)
            }
            "vision.layout.delete" => {
                let id = v.get("id").and_then(|x| x.as_str()).ok_or("id ausente")?;
                let mut all = self.layouts();
                all.retain(|x| x.id != id);
                self.set_setting_json(K_LAYOUTS, &json!(all))?;
                json!(true)
            }
            "vision.analyze" => {
                let path = v.get("path").and_then(|x| x.as_str()).ok_or("path ausente")?;
                let bytes = std::fs::read(path).map_err(|e| format!("leitura: {e}"))?;
                self.vision_frame(Frame::decode(&bytes)?, v, false)?
            }
            "vision.sequence.reset" => {
                *self.vision_seq.lock().unwrap_or_else(|p| p.into_inner()) = None;
                json!(true)
            }
            "vision.sequence" => {
                // Gravações: frames extraídos (arquivos) processados um a um; nada é mantido em memória além do frame atual.
                let paths: Vec<String> = de(&v["paths"])?;
                let layout = self.layout(v.get("layout_id").and_then(|x| x.as_str()).ok_or("layout_id ausente")?)?;
                let lib = self.library();
                let mut seq = SequenceAnalyzer::default();
                let mut timeline = Vec::new();
                let mut last = Value::Null;
                for (i, p) in paths.iter().enumerate() {
                    let f = match std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| Frame::decode(&b)) {
                        Ok(f) => f,
                        Err(e) => {
                            timeline.push(json!({"frame": i, "error": e}));
                            continue;
                        }
                    };
                    if let Some(r) = seq.push(&f, &layout, &lib) {
                        let hp: Vec<Value> = r.regions.iter().filter_map(|x| x.hp.as_ref().map(|h| json!([x.id, h.pct, h.confidence]))).collect();
                        timeline.push(json!({"frame": i, "path": p, "hp": hp}));
                        last = json!(r);
                    }
                }
                json!({"processed": seq.processed, "skipped": seq.skipped, "timeline": timeline, "last": last})
            }
            "vision.learn" => {
                let id = v.get("region_id").and_then(|x| x.as_str()).ok_or("region_id ausente")?;
                let label = v.get("label").and_then(|x| x.as_str()).ok_or("label ausente")?;
                let layout = self.layout(v.get("layout_id").and_then(|x| x.as_str()).ok_or("layout_id ausente")?)?;
                let region = layout.regions.iter().find(|r| r.id == id).ok_or("região inexistente")?;
                let kind = match region.kind {
                    RegionKind::Sprite => "species".to_string(),
                    RegionKind::Icon => id.split('.').next_back().unwrap_or("icon").to_string(),
                    _ => return Err("só regiões de sprite/ícone aprendem templates".into()),
                };
                if kind == "species" && ds.species(label).is_none() {
                    return Err(format!("espécie desconhecida: {label}"));
                }
                let crop = {
                    let g = self.last_frame.lock().unwrap_or_else(|p| p.into_inner());
                    let f = g.as_ref().ok_or("nenhum frame analisado")?;
                    f.crop(&region.rect.to_px(f))
                };
                let mut lib = self.library();
                lib.learn(&crop, &crate::data::to_id(label), &kind);
                let n = lib.templates.len();
                self.save_library(lib)?;
                json!({"templates": n})
            }
            "vision.library.stats" => {
                let lib = self.library();
                let mut by: std::collections::BTreeMap<String, usize> = Default::default();
                for t in &lib.templates {
                    *by.entry(t.kind.clone()).or_default() += 1;
                }
                json!({"total": lib.templates.len(), "by_kind": by})
            }
            "vision.library.clear" => {
                self.save_library(TemplateLibrary::default())?;
                json!(true)
            }
            "vision.match_name" => json!(vision::match_name(
                &ds,
                v.get("text").and_then(|x| x.as_str()).unwrap_or(""),
                v.get("kind").and_then(|x| x.as_str()).unwrap_or("species"),
                self.translations().as_ref(),
                5
            )),
            "vision.parse_text" => {
                let lines: Vec<String> = de(&v["lines"])?;
                json!(vision::parse_battle_text(&ds, &lines, &self.patterns(), self.translations().as_ref()))
            }
            "vision.patterns.get" => json!(self.patterns()),
            "vision.patterns.set" => {
                let p: TextPatterns = de(&v["patterns"])?;
                if p.patterns.is_empty() {
                    return Err("lista de padrões vazia".into());
                }
                self.set_setting_json(K_PATTERNS, &json!(p))?;
                json!(true)
            }
            "vision.translations.import" => {
                let t: Translations = de(&v["map"])?;
                let unknown = t.keys().filter(|k| ds.species(k).is_none() && ds.move_(k).is_none() && ds.item(k).is_none() && ds.ability(k).is_none()).count();
                if unknown > 0 {
                    return Err(format!("{unknown} id(s) inexistentes no dataset"));
                }
                self.set_setting_json(K_TRANSLATIONS, &json!(t))?;
                json!({"entries": t.len()})
            }
            "vision.apply" => {
                // Aplica na sessão somente leituras confiáveis ou corrigidas; devolve pendências para confirmação manual.
                let reading: vision::FrameReading = de(&v["reading"])?;
                let events: Vec<vision::TextEvent> = v.get("events").map(de).transpose()?.unwrap_or_default();
                let corrections = v.get("corrections").cloned().unwrap_or(json!({}));
                let sess = serde_json::to_value(self.sessions.current().ok_or("sem sessão ativa")?).map_err(|e| e.to_string())?;
                let r = vision::to_session_patch(&sess, &reading, &events, &corrections);
                let updated = self.dispatch("session.update", &r["patch"])?;
                json!({"session": updated, "applied": r["applied"], "pending": r["pending"]})
            }
            _ => return Err(format!("método desconhecido: {m}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::Frame;

    fn png(f: &Frame) -> Vec<u8> {
        let img = image::RgbaImage::from_raw(f.w, f.h, f.rgba.clone()).unwrap();
        let mut c = std::io::Cursor::new(Vec::new());
        img.write_to(&mut c, image::ImageFormat::Png).unwrap();
        c.into_inner()
    }

    fn call(e: &Engine, m: &str, p: Value) -> Value {
        let r: Value = serde_json::from_str(&e.handle(&json!({"method": m, "params": p}).to_string())).unwrap();
        assert_eq!(r["ok"], true, "{m}: {r}");
        r["result"].clone()
    }

    #[test]
    fn vision_api_flow() {
        let e = Engine::new(":memory:").unwrap();
        let mut lay: Layout = serde_json::from_value(call(&e, "vision.layout.template", json!({"format": "singles"}))).unwrap();
        assert_eq!(lay.validation, "uncalibrated");
        // Usuário calibra a barra de HP sobre a captura (fixture sintética)
        lay.regions.iter_mut().find(|r| r.id == "opp0.hp").unwrap().rect = Rect { x: 0.1, y: 0.1, w: 0.25, h: 0.025 };
        lay.regions.iter_mut().find(|r| r.id == "opp0.sprite").unwrap().rect = Rect { x: 0.3, y: 0.4, w: 0.2, h: 0.3 };
        lay.validation = "user_calibrated".into();
        call(&e, "vision.layout.save", json!({"layout": lay}));
        let dir = std::env::temp_dir().join(format!("sybero-vis-{}", crate::session::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = crate::vision::tests::synthetic(1280, 720, 55.0, [60, 200, 90], Some((420, 300, [200, 60, 40])));
        let p = dir.join("a.png");
        std::fs::write(&p, png(&f)).unwrap();
        let r = call(&e, "vision.analyze", json!({"path": p, "layout_id": lay.id}));
        let hp = r["reading"]["regions"].as_array().unwrap().iter().find(|x| x["id"] == "opp0.hp").unwrap().clone();
        assert!((hp["hp"]["pct"].as_f64().unwrap() - 55.0).abs() < 1.5);
        // Correção manual ensina o template
        assert_eq!(call(&e, "vision.learn", json!({"region_id": "opp0.sprite", "label": "Kingambit", "layout_id": lay.id}))["templates"], 1);
        let r2 = call(&e, "vision.analyze", json!({"path": p, "layout_id": lay.id}));
        let sp = r2["reading"]["regions"].as_array().unwrap().iter().find(|x| x["id"] == "opp0.sprite").unwrap().clone();
        assert_eq!(sp["matches"][0][0], "kingambit");
        // Aplicação na sessão
        let gar = json!({"species": "garchomp", "ability": "roughskin", "nature": "jolly", "moves": ["earthquake"]});
        call(&e, "session.start", json!({"format": "singles", "members": [gar]}));
        let ev = call(&e, "vision.parse_text", json!({"lines": ["The opposing Kingambit used Sucker Punch!"]}));
        let ap = call(&e, "vision.apply", json!({"reading": r2["reading"], "events": ev, "corrections": {"opp0.sprite": "kingambit"}}));
        assert_eq!(ap["session"]["opponent"][0]["species"], "kingambit");
        assert_eq!(ap["session"]["opponent"][0]["revealed_moves"][0], "suckerpunch");
        // Sequência: frames repetidos descartados
        let seq = call(&e, "vision.sequence", json!({"paths": [p, p, p], "layout_id": lay.id}));
        assert_eq!((seq["processed"].as_u64(), seq["skipped"].as_u64()), (Some(1), Some(2)));
        // Captura ao vivo bloqueada sem autorização
        assert!(e.vision_frame(f.clone(), &json!({"layout_id": lay.id}), true).is_err());
        call(&e, "settings.set", json!({"key": "live_assist_authorized", "value": "true"}));
        assert!(e.vision_frame(f, &json!({"layout_id": lay.id}), true).is_ok());
        // Layout inválido rejeitado
        lay.regions[0].rect.x = 1.5;
        let bad: Value = serde_json::from_str(&e.handle(&json!({"method": "vision.layout.save", "params": {"layout": lay}}).to_string())).unwrap();
        assert_eq!(bad["ok"], false);
        let _ = std::fs::remove_dir_all(dir);
    }
}
