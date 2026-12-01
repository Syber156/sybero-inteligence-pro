//! Vision Engine: processamento de imagem leve para capturas e gravações.
//! Recortes calibrados, hash perceptual (dHash/aHash), detecção de mudança entre frames,
//! leitura de barras de HP, reconhecimento por biblioteca de templates aprendida com o usuário,
//! correspondência aproximada de nomes (texto vindo de OCR da plataforma) e interpretação de textos de batalha.
//! Nunca inventa informação: leituras abaixo do limiar de confiança exigem confirmação manual.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::data::Dataset;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ---------------- Frame ----------------

/// Imagem RGBA8 em memória (um frame por vez; gravações são processadas em streaming).
#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    /// Decodifica PNG/JPEG.
    pub fn decode(bytes: &[u8]) -> Result<Frame, String> {
        let img = image::load_from_memory(bytes).map_err(|e| format!("imagem inválida: {e}"))?.to_rgba8();
        let (w, h) = img.dimensions();
        if w < 16 || h < 16 {
            return Err("imagem muito pequena".into());
        }
        Ok(Frame { w, h, rgba: img.into_raw() })
    }
    /// A partir de buffer RGBA com stride (ex.: ImageReader do Android).
    pub fn from_rgba(w: u32, h: u32, stride: u32, data: &[u8]) -> Result<Frame, String> {
        let row = (w * 4) as usize;
        let stride = stride.max(w * 4) as usize;
        if data.len() < stride * (h as usize - 1) + row {
            return Err("buffer RGBA incompleto".into());
        }
        let mut out = Vec::with_capacity(row * h as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * stride..y * stride + row]);
        }
        Ok(Frame { w, h, rgba: out })
    }
    #[inline]
    pub fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.w + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }
    pub fn aspect(&self) -> f32 {
        self.w as f32 / self.h as f32
    }
    pub fn crop(&self, r: &PxRect) -> Frame {
        let mut out = Vec::with_capacity((r.w * r.h * 4) as usize);
        for y in r.y..r.y + r.h {
            let s = ((y * self.w + r.x) * 4) as usize;
            out.extend_from_slice(&self.rgba[s..s + (r.w * 4) as usize]);
        }
        Frame { w: r.w, h: r.h, rgba: out }
    }
    /// Reduz para tons de cinza tw×th por média de blocos (buffer de saída reutilizável).
    pub fn gray_resize_into(&self, tw: u32, th: u32, out: &mut Vec<u8>) {
        out.clear();
        out.reserve((tw * th) as usize);
        for ty in 0..th {
            let (y0, y1) = (ty * self.h / th, ((ty + 1) * self.h / th).max(ty * self.h / th + 1).min(self.h));
            for tx in 0..tw {
                let (x0, x1) = (tx * self.w / tw, ((tx + 1) * self.w / tw).max(tx * self.w / tw + 1).min(self.w));
                let (mut sum, mut n) = (0u32, 0u32);
                // amostragem esparsa em blocos grandes (custo limitado)
                let sy = ((y1 - y0) / 4).max(1);
                let sx = ((x1 - x0) / 4).max(1);
                let mut y = y0;
                while y < y1 {
                    let mut x = x0;
                    while x < x1 {
                        let p = self.px(x, y);
                        sum += (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000;
                        n += 1;
                        x += sx;
                    }
                    y += sy;
                }
                out.push((sum / n.max(1)) as u8);
            }
        }
    }
    pub fn gray_resize(&self, tw: u32, th: u32) -> Vec<u8> {
        let mut v = Vec::new();
        self.gray_resize_into(tw, th, &mut v);
        v
    }
}

/// Retângulo normalizado (0..1) relativo ao frame.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PxRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn valid(&self) -> bool {
        self.x >= 0.0 && self.y >= 0.0 && self.w > 0.0 && self.h > 0.0 && self.x + self.w <= 1.0001 && self.y + self.h <= 1.0001
    }
    pub fn to_px(&self, f: &Frame) -> PxRect {
        let x = ((self.x * f.w as f32) as u32).min(f.w - 1);
        let y = ((self.y * f.h as f32) as u32).min(f.h - 1);
        PxRect { x, y, w: ((self.w * f.w as f32) as u32).clamp(1, f.w - x), h: ((self.h * f.h as f32) as u32).clamp(1, f.h - y) }
    }
}

// ---------------- Hash perceptual e mudança ----------------

/// dHash 64 bits (gradiente horizontal em 9×8).
pub fn dhash(f: &Frame) -> u64 {
    let g = f.gray_resize(9, 8);
    let mut h = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            h = (h << 1) | (g[y * 9 + x] < g[y * 9 + x + 1]) as u64;
        }
    }
    h
}

/// aHash 64 bits (8×8 vs média).
pub fn ahash(f: &Frame) -> u64 {
    let g = f.gray_resize(8, 8);
    let mean = g.iter().map(|v| *v as u32).sum::<u32>() / 64;
    g.iter().fold(0u64, |h, v| (h << 1) | (*v as u32 > mean) as u64)
}

pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Evita processar frames idênticos/quase idênticos (buffers reutilizados).
pub struct ChangeDetector {
    last_hash: Option<u64>,
    last_small: Vec<u8>,
    cur: Vec<u8>,
    pub threshold: f32,
}

impl Default for ChangeDetector {
    fn default() -> Self {
        ChangeDetector { last_hash: None, last_small: Vec::new(), cur: Vec::new(), threshold: 10.0 }
    }
}

impl ChangeDetector {
    /// Retorna true se o frame difere do último aceito.
    pub fn accept(&mut self, f: &Frame) -> bool {
        let h = dhash(f);
        // Grade 64×36: mudança local (ex.: barra de HP) altera ao menos um bloco de forma perceptível,
        // enquanto ruído de compressão fica abaixo do limiar por bloco.
        f.gray_resize_into(64, 36, &mut self.cur);
        let changed = match self.last_hash {
            None => true,
            Some(prev) => {
                let max_block = self.cur.iter().zip(&self.last_small).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs()).max().unwrap_or(0) as f32;
                hamming(prev, h) > 2 || max_block > self.threshold
            }
        };
        if changed {
            self.last_hash = Some(h);
            std::mem::swap(&mut self.last_small, &mut self.cur);
        }
        changed
    }
}

// ---------------- Barra de HP ----------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HpReading {
    pub pct: f32,
    pub confidence: f32,
    pub color: String,
}

fn hsv(p: [u8; 4]) -> (f32, f32, f32) {
    let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (if h < 0.0 { h + 360.0 } else { h }, if mx == 0.0 { 0.0 } else { d / mx }, mx)
}

/// Classe de cor de preenchimento: 0 = vazio, 1 = verde, 2 = amarelo, 3 = vermelho.
fn fill_class(p: [u8; 4]) -> u8 {
    let (h, s, v) = hsv(p);
    if s < 0.35 || v < 0.30 {
        return 0;
    }
    if (70.0..=170.0).contains(&h) {
        1
    } else if (35.0..70.0).contains(&h) {
        2
    } else if !(20.0..340.0).contains(&h) {
        3
    } else {
        0
    }
}

/// Lê a fração preenchida de uma barra de HP calibrada (região justa à barra, preenchimento da esquerda).
pub fn read_hp_bar(f: &Frame, r: &Rect) -> Option<HpReading> {
    let pr = r.to_px(f);
    if pr.w < 8 {
        return None;
    }
    let rows: Vec<u32> = [pr.h / 3, pr.h / 2, 2 * pr.h / 3].iter().map(|d| pr.y + (*d).min(pr.h - 1)).collect();
    let mut cols = Vec::with_capacity(pr.w as usize);
    let mut counts = [0u32; 4];
    for x in pr.x..pr.x + pr.w {
        let mut votes = [0u8; 4];
        for y in &rows {
            votes[fill_class(f.px(x, *y)) as usize] += 1;
        }
        let c = (0..4).max_by_key(|i| votes[*i]).unwrap() as u8;
        counts[c as usize] += 1;
        cols.push(c);
    }
    // Prefixo preenchido tolerando lacunas de até 2 px
    let mut end = 0usize;
    let mut gap = 0;
    for (i, c) in cols.iter().enumerate() {
        if *c != 0 {
            end = i + 1;
            gap = 0;
        } else {
            gap += 1;
            if gap > 2 {
                break;
            }
        }
    }
    let stray = cols[end.min(cols.len())..].iter().filter(|c| **c != 0).count() as f32;
    let filled_in_prefix = cols[..end].iter().filter(|c| **c != 0).count() as f32;
    let pct = end as f32 / cols.len() as f32 * 100.0;
    let dominant = (1..4).max_by_key(|i| counts[*i]).unwrap();
    let color = ["", "green", "yellow", "red"][dominant].to_string();
    // Coerência cor × percentual (convenção da série: verde > 50%, amarelo 20–50%, vermelho < 20%)
    let coherent = match dominant {
        1 => pct > 45.0,
        2 => (15.0..=55.0).contains(&pct),
        _ => pct < 25.0,
    };
    let contiguity = if end == 0 { 1.0 } else { filled_in_prefix / end as f32 };
    let mut conf = contiguity * (1.0 - stray / cols.len() as f32).max(0.0) * if coherent || end == 0 { 1.0 } else { 0.6 };
    // Barra sem preenchimento é indistinguível de região mal calibrada: sempre exige confirmação.
    if end == 0 {
        conf = conf.min(0.4);
    }
    Some(HpReading { pct: (pct * 10.0).round() / 10.0, confidence: (conf * 100.0).round() / 100.0, color: if end == 0 { "empty".into() } else { color } })
}

// ---------------- Biblioteca de templates ----------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Template {
    pub label: String,
    pub kind: String,
    pub dhash: u64,
    pub ahash: u64,
    pub thumb: Vec<u8>,
}

/// Templates aprendidos a partir de correções do usuário (o app não embute sprites proprietários).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TemplateLibrary {
    pub templates: Vec<Template>,
}

const THUMB: u32 = 16;

fn ncc(a: &[u8], b: &[u8]) -> f32 {
    let n = a.len().min(b.len()) as f32;
    if n == 0.0 {
        return 0.0;
    }
    let ma = a.iter().map(|v| *v as f32).sum::<f32>() / n;
    let mb = b.iter().map(|v| *v as f32).sum::<f32>() / n;
    let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (p, q) = (*x as f32 - ma, *y as f32 - mb);
        num += p * q;
        da += p * p;
        db += q * q;
    }
    if da == 0.0 || db == 0.0 {
        return if da == db { 1.0 } else { 0.0 };
    }
    num / (da.sqrt() * db.sqrt())
}

impl TemplateLibrary {
    pub fn learn(&mut self, crop: &Frame, label: &str, kind: &str) {
        let t = Template { label: label.into(), kind: kind.into(), dhash: dhash(crop), ahash: ahash(crop), thumb: crop.gray_resize(THUMB, THUMB) };
        // evita duplicatas quase idênticas do mesmo rótulo
        if !self.templates.iter().any(|x| x.label == t.label && x.kind == t.kind && hamming(x.dhash, t.dhash) <= 1) {
            self.templates.push(t);
        }
    }
    /// Candidatos ordenados por similaridade (0..1).
    pub fn matches(&self, crop: &Frame, kind: &str, limit: usize) -> Vec<(String, f32)> {
        let (d, a, th) = (dhash(crop), ahash(crop), crop.gray_resize(THUMB, THUMB));
        let mut best: Vec<(String, f32)> = Vec::new();
        for t in self.templates.iter().filter(|t| t.kind == kind) {
            let hs = 1.0 - (hamming(d, t.dhash) + hamming(a, t.ahash)) as f32 / 128.0;
            let s = (0.5 * hs + 0.5 * ncc(&th, &t.thumb).max(0.0)).clamp(0.0, 1.0);
            match best.iter_mut().find(|(l, _)| *l == t.label) {
                Some(e) => e.1 = e.1.max(s),
                None => best.push((t.label.clone(), s)),
            }
        }
        best.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap());
        best.truncate(limit);
        best
    }
}

// ---------------- Layout e calibração ----------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    HpBar,
    Sprite,
    Text,
    Icon,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Region {
    /// Convenção: "opp0.hp", "opp0.sprite", "opp0.name", "me0.hp", "me1.sprite", "text", "weather", "turn"...
    pub id: String,
    pub kind: RegionKind,
    pub rect: Rect,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    pub id: String,
    pub name: String,
    /// Proporção largura/altura da captura em que foi calibrado.
    pub aspect: f32,
    #[serde(default)]
    pub language: String,
    /// "user_calibrated" | "uncalibrated"
    pub validation: String,
    pub regions: Vec<Region>,
}

impl Layout {
    pub fn validate(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.regions.is_empty() {
            v.push("layout sem regiões".into());
        }
        for r in &self.regions {
            if !r.rect.valid() {
                v.push(format!("região {} fora dos limites", r.id));
            }
        }
        let mut ids: Vec<&str> = self.regions.iter().map(|r| r.id.as_str()).collect();
        ids.sort();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            v.push("ids de região duplicados".into());
        }
        v
    }
}

// ---------------- Leitura de frame ----------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RegionReading {
    pub id: String,
    pub kind: RegionKind,
    pub px: PxRect,
    pub hp: Option<HpReading>,
    pub matches: Vec<(String, f32)>,
    pub confidence: f32,
    pub needs_confirmation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FrameReading {
    pub width: u32,
    pub height: u32,
    pub aspect_ok: bool,
    pub frame_hash: String,
    pub regions: Vec<RegionReading>,
    pub warnings: Vec<String>,
}

pub const CONFIRM_THRESHOLD: f32 = 0.75;

pub fn analyze_frame(f: &Frame, layout: &Layout, lib: &TemplateLibrary) -> FrameReading {
    let mut warnings = layout.validate();
    let aspect_ok = (f.aspect() - layout.aspect).abs() / layout.aspect < 0.03;
    if !aspect_ok {
        warnings.push(format!("proporção da imagem ({:.3}) difere do layout ({:.3}): recalibre", f.aspect(), layout.aspect));
    }
    if layout.validation != "user_calibrated" {
        warnings.push("layout não calibrado: leituras exigem confirmação".into());
    }
    let regions = layout
        .regions
        .iter()
        .filter(|r| r.rect.valid())
        .map(|r| {
            let px = r.rect.to_px(f);
            let (hp, matches, conf) = match r.kind {
                RegionKind::HpBar => {
                    let h = read_hp_bar(f, &r.rect);
                    let c = h.as_ref().map(|x| x.confidence).unwrap_or(0.0);
                    (h, vec![], c)
                }
                RegionKind::Sprite | RegionKind::Icon => {
                    let kind = if r.kind == RegionKind::Sprite { "species" } else { r.id.split('.').next_back().unwrap_or("icon") };
                    let m = lib.matches(&f.crop(&px), kind, 3);
                    // confiança: melhor score com margem sobre o segundo
                    let c = match (m.first(), m.get(1)) {
                        (Some(a), Some(b)) => (a.1 * (0.5 + (a.1 - b.1).min(0.5))).min(1.0),
                        (Some(a), None) => a.1 * 0.85,
                        _ => 0.0,
                    };
                    (None, m, c)
                }
                RegionKind::Text => (None, vec![], 0.0), // texto vem do OCR da plataforma
            };
            let conf = if layout.validation == "user_calibrated" && aspect_ok { conf } else { conf * 0.5 };
            RegionReading {
                id: r.id.clone(),
                kind: r.kind,
                px,
                hp,
                matches,
                confidence: (conf * 100.0).round() / 100.0,
                needs_confirmation: r.kind != RegionKind::Text && conf < CONFIRM_THRESHOLD,
            }
        })
        .collect();
    FrameReading { width: f.w, height: f.h, aspect_ok, frame_hash: format!("{:016x}", dhash(f)), regions, warnings }
}

// ---------------- Texto: nomes e frases de batalha ----------------

fn norm(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' | '‘' => '\'',
            c => c.to_ascii_lowercase(),
        })
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Similaridade 0..1 por distância de Levenshtein normalizada (tolerante a erros de OCR).
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (norm(a).chars().collect(), norm(b).chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + (a[i - 1] != b[j - 1]) as usize);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    1.0 - prev[b.len()] as f32 / a.len().max(b.len()) as f32
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NameMatch {
    pub id: String,
    pub name: String,
    pub score: f32,
}

/// Tabela opcional de nomes localizados (id -> nome), importada pelo usuário. Nenhuma tradução é inventada.
pub type Translations = std::collections::HashMap<String, String>;

pub fn match_name(ds: &Dataset, text: &str, kind: &str, tr: Option<&Translations>, limit: usize) -> Vec<NameMatch> {
    let pool: Vec<(String, String)> = match kind {
        "move" => ds.moves.iter().map(|m| (m.id.clone(), m.name.clone())).collect(),
        "item" => ds.items.iter().map(|m| (m.id.clone(), m.name.clone())).collect(),
        "ability" => ds.abilities.iter().map(|m| (m.id.clone(), m.name.clone())).collect(),
        _ => ds.species.iter().map(|m| (m.id.clone(), m.name.clone())).collect(),
    };
    let mut v: Vec<NameMatch> = pool
        .into_iter()
        .map(|(id, name)| {
            let mut s = similarity(text, &name);
            if let Some(local) = tr.and_then(|t| t.get(&id)) {
                s = s.max(similarity(text, local));
            }
            NameMatch { id, name, score: (s * 100.0).round() / 100.0 }
        })
        .filter(|m| m.score >= 0.5)
        .collect();
    v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then(a.name.len().cmp(&b.name.len())));
    v.truncate(limit);
    v
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextPattern {
    pub event: String,
    pub side: String,
    pub template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextPatterns {
    pub schema_version: u32,
    pub language: String,
    pub validation: String,
    #[serde(default)]
    pub notes: String,
    pub patterns: Vec<TextPattern>,
}

impl TextPatterns {
    pub fn builtin_en() -> TextPatterns {
        serde_json::from_str(include_str!("../../../shared/vision/text_patterns_en.json")).expect("padrões embutidos")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextEvent {
    pub event: String,
    pub side: String,
    pub raw: String,
    pub fields: Vec<(String, String)>,
    pub resolved: Vec<(String, NameMatch)>,
    pub confidence: f32,
}

/// Casa uma linha com um template "{a} literal {b}!" (literais exatos após normalização de espaços).
fn match_template(line: &str, tpl: &str) -> Option<Vec<(String, String)>> {
    let mut parts: Vec<(bool, String)> = Vec::new(); // (é placeholder, texto)
    let mut rest = tpl;
    while let Some(s) = rest.find('{') {
        if s > 0 {
            parts.push((false, rest[..s].to_string()));
        }
        let e = rest[s..].find('}')? + s;
        parts.push((true, rest[s + 1..e].to_string()));
        rest = &rest[e + 1..];
    }
    if !rest.is_empty() {
        parts.push((false, rest.to_string()));
    }
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let low = line.to_lowercase();
    let mut pos = 0usize;
    let mut fields = Vec::new();
    let mut pending: Option<String> = None;
    for (is_ph, t) in &parts {
        if *is_ph {
            pending = Some(t.clone());
            continue;
        }
        let lit = t.to_lowercase();
        let found = if pending.is_some() {
            low[pos..].find(&lit).map(|i| i + pos)?
        } else {
            if !low[pos..].starts_with(&lit) {
                return None;
            }
            pos
        };
        if let Some(name) = pending.take() {
            let val = line[pos..found].trim().to_string();
            if val.is_empty() {
                return None;
            }
            fields.push((name, val));
        }
        pos = found + lit.len();
    }
    if let Some(name) = pending {
        let val = line[pos..].trim().to_string();
        if val.is_empty() {
            return None;
        }
        fields.push((name, val));
    } else if pos != low.len() {
        return None;
    }
    Some(fields)
}

/// Interpreta linhas de texto (de OCR) em eventos; nomes resolvidos por similaridade contra o dataset.
pub fn parse_battle_text(ds: &Dataset, lines: &[String], pats: &TextPatterns, tr: Option<&Translations>) -> Vec<TextEvent> {
    let mut out = Vec::new();
    for raw in lines {
        for p in &pats.patterns {
            let Some(fields) = match_template(raw, &p.template) else { continue };
            let mut resolved = Vec::new();
            let mut conf: f32 = 1.0;
            for (k, v) in &fields {
                let kind = match k.as_str() {
                    "move" => "move",
                    "item" => "item",
                    "ability" => "ability",
                    "trainer" => continue,
                    _ => "species",
                };
                match match_name(ds, v, kind, tr, 1).into_iter().next() {
                    Some(m) => {
                        conf = conf.min(m.score);
                        resolved.push((k.clone(), m));
                    }
                    None => conf = 0.0,
                }
            }
            out.push(TextEvent {
                event: p.event.clone(),
                side: p.side.clone(),
                raw: raw.clone(),
                fields,
                resolved,
                confidence: (conf * 100.0).round() / 100.0,
            });
            break;
        }
    }
    out
}

// ---------------- Integração com a sessão ----------------

/// Converte leituras confirmadas/confiáveis em um patch para `session.update`.
/// Somente regiões com confiança >= limiar ou corrigidas pelo usuário são aplicadas; o resto vai para `pending`.
pub fn to_session_patch(session: &Value, reading: &FrameReading, events: &[TextEvent], corrections: &Value) -> Value {
    let mut opp = session.get("opponent").cloned().unwrap_or(json!([]));
    let mut mine = session.get("mine").cloned().unwrap_or(json!([]));
    let mut field = session.get("field").cloned().unwrap_or(json!({}));
    let mut pending = Vec::new();
    let mut applied = Vec::new();
    let corr = |id: &str| corrections.get(id).cloned();
    for r in &reading.regions {
        let mut parts = r.id.split('.');
        let (who, what) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (side, slot) = if let Some(n) = who.strip_prefix("opp") {
            ("opp", n.parse::<usize>().ok())
        } else if let Some(n) = who.strip_prefix("me") {
            ("me", n.parse::<usize>().ok())
        } else {
            ("", None)
        };
        let Some(slot) = slot else { continue };
        let value: Option<Value> = corr(&r.id).or_else(|| {
            if r.needs_confirmation {
                None
            } else {
                match what {
                    "hp" => r.hp.as_ref().map(|h| json!(h.pct)),
                    "sprite" => r.matches.first().map(|m| json!(m.0)),
                    _ => None,
                }
            }
        });
        let Some(value) = value else {
            if r.kind != RegionKind::Text {
                pending.push(r.id.clone());
            }
            continue;
        };
        if side == "opp" {
            let arr = opp.as_array_mut().unwrap();
            let idx = arr.iter().position(|o| o.get("active_slot").and_then(|x| x.as_u64()) == Some(slot as u64));
            match (what, idx) {
                ("sprite", None) => arr.push(json!({"species": value, "active_slot": slot, "hp_pct": 100.0, "revealed_moves": []})),
                ("sprite", Some(i)) => {
                    if arr[i]["species"] != value {
                        arr[i] = json!({"species": value, "active_slot": slot, "hp_pct": 100.0, "revealed_moves": []});
                    }
                }
                ("hp", Some(i)) => arr[i]["hp_pct"] = value,
                ("hp", None) => {
                    pending.push(r.id.clone());
                    continue;
                }
                _ => continue,
            }
        } else if let ("hp", Some(arr)) = (what, mine.as_array_mut()) {
            match arr.iter_mut().find(|m| m.get("active_slot").and_then(|x| x.as_u64()) == Some(slot as u64)) {
                Some(m) => m["hp_pct"] = value,
                None => {
                    pending.push(r.id.clone());
                    continue;
                }
            }
        } else {
            continue;
        }
        applied.push(r.id.clone());
    }
    for e in events.iter().filter(|e| e.confidence >= CONFIRM_THRESHOLD) {
        let name = |k: &str| e.resolved.iter().find(|(f, _)| f == k).map(|(_, m)| m.id.clone());
        match e.event.as_str() {
            "move" if e.side == "opp" => {
                if let (Some(mon), Some(mv)) = (name("mon"), name("move")) {
                    if let Some(o) = opp.as_array_mut().unwrap().iter_mut().find(|o| o["species"] == json!(mon)) {
                        let rm = o["revealed_moves"].as_array_mut().map(|a| {
                            if !a.contains(&json!(mv)) && a.len() < 4 {
                                a.push(json!(mv));
                            }
                        });
                        if rm.is_none() {
                            o["revealed_moves"] = json!([mv]);
                        }
                        applied.push(e.raw.clone());
                    }
                }
            }
            "faint" if e.side == "opp" => {
                if let Some(mon) = name("mon") {
                    if let Some(o) = opp.as_array_mut().unwrap().iter_mut().find(|o| o["species"] == json!(mon)) {
                        o["hp_pct"] = json!(0.0);
                        applied.push(e.raw.clone());
                    }
                }
            }
            "weather_rain" => {
                field["weather"] = json!("Rain");
                applied.push(e.raw.clone());
            }
            "weather_sun" => {
                field["weather"] = json!("Sun");
                applied.push(e.raw.clone());
            }
            "weather_sand" => {
                field["weather"] = json!("Sand");
                applied.push(e.raw.clone());
            }
            "weather_snow" => {
                field["weather"] = json!("Snow");
                applied.push(e.raw.clone());
            }
            "trick_room" => {
                field["trick_room"] = json!(!field["trick_room"].as_bool().unwrap_or(false));
                applied.push(e.raw.clone());
            }
            "tailwind_self" => {
                field["my_tailwind"] = json!(true);
                applied.push(e.raw.clone());
            }
            "tailwind_opp" => {
                field["opp_tailwind"] = json!(true);
                applied.push(e.raw.clone());
            }
            ev if ev.starts_with("status_") && e.side == "opp" => {
                if let Some(mon) = name("mon") {
                    if let Some(o) = opp.as_array_mut().unwrap().iter_mut().find(|o| o["species"] == json!(mon)) {
                        o["status"] = json!(&ev[7..]);
                        applied.push(e.raw.clone());
                    }
                }
            }
            _ => {}
        }
    }
    for e in events.iter().filter(|e| e.confidence < CONFIRM_THRESHOLD) {
        pending.push(format!("texto: {}", e.raw));
    }
    json!({"patch": {"opponent": opp, "mine": mine, "field": field}, "applied": applied, "pending": pending})
}

// ---------------- Sequências (gravações) ----------------

/// Agregador em streaming: descarta frames repetidos e suaviza HP pela mediana das últimas leituras.
#[derive(Default)]
pub struct SequenceAnalyzer {
    detector: ChangeDetector,
    history: std::collections::HashMap<String, Vec<f32>>,
    pub processed: u32,
    pub skipped: u32,
}

impl SequenceAnalyzer {
    pub fn push(&mut self, f: &Frame, layout: &Layout, lib: &TemplateLibrary) -> Option<FrameReading> {
        if !self.detector.accept(f) {
            self.skipped += 1;
            return None;
        }
        self.processed += 1;
        let mut r = analyze_frame(f, layout, lib);
        for reg in r.regions.iter_mut() {
            if let Some(h) = reg.hp.as_mut() {
                let hist = self.history.entry(reg.id.clone()).or_default();
                hist.push(h.pct);
                if hist.len() > 5 {
                    hist.remove(0);
                }
                let mut s = hist.clone();
                s.sort_by(|a, b| a.partial_cmp(b).unwrap());
                h.pct = s[s.len() / 2];
            }
        }
        Some(r)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::data::fixtures::dataset;

    /// Gera imagem sintética de teste (fixture): fundo escuro, barra de HP com preenchimento `pct` e cor dada.
    pub fn synthetic(w: u32, h: u32, pct: f32, color: [u8; 3], block: Option<(u32, u32, [u8; 3])>) -> Frame {
        let mut f = Frame { w, h, rgba: vec![0; (w * h * 4) as usize] };
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let bar = y >= h / 10 && y < h / 10 + h / 40 && x >= w / 10 && x < w / 10 + w / 4;
                let filled = bar && ((x - w / 10) as f32) < (w / 4) as f32 * pct / 100.0;
                let mut c = if filled {
                    color
                } else if bar {
                    [40, 40, 40]
                } else {
                    [20, 24, 30]
                };
                if let Some((bx, by, bc)) = block {
                    if x >= bx && x < bx + 40 && y >= by && y < by + 40 {
                        c = [bc[0].wrapping_add(((x * 7) % 50) as u8), bc[1].wrapping_add(((y * 5) % 60) as u8), bc[2]];
                    }
                }
                f.rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        f
    }
    fn bar_rect() -> Rect {
        Rect { x: 0.1, y: 0.1, w: 0.25, h: 0.025 }
    }

    #[test]
    fn hp_bar_reading_accuracy() {
        for (pct, col, name) in
            [(100.0, [60, 200, 90], "green"), (73.0, [60, 200, 90], "green"), (35.0, [230, 200, 40], "yellow"), (12.0, [220, 40, 40], "red")]
        {
            let f = synthetic(1280, 720, pct, col, None);
            let r = read_hp_bar(&f, &bar_rect()).unwrap();
            assert!((r.pct - pct).abs() <= 1.5, "pct {pct} lido {}", r.pct);
            assert_eq!(r.color, name);
            assert!(r.confidence >= 0.9, "{r:?}");
        }
        let empty = read_hp_bar(&synthetic(1280, 720, 0.0, [0, 0, 0], None), &bar_rect()).unwrap();
        assert_eq!(empty.pct, 0.0);
        assert!(empty.confidence < CONFIRM_THRESHOLD, "HP 0% nunca é aplicado sem confirmação");
        // Incoerência cor × percentual reduz confiança
        let odd = read_hp_bar(&synthetic(1280, 720, 90.0, [220, 40, 40], None), &bar_rect()).unwrap();
        assert!(odd.confidence < 0.75);
    }

    #[test]
    fn change_detection_skips_identical_frames() {
        let mut d = ChangeDetector::default();
        let a = synthetic(640, 360, 80.0, [60, 200, 90], None);
        let b = synthetic(640, 360, 20.0, [220, 40, 40], Some((300, 200, [200, 50, 200])));
        assert!(d.accept(&a));
        assert!(!d.accept(&a.clone()));
        // ruído de compressão (±2) não conta como mudança
        let mut noisy = a.clone();
        for (i, v) in noisy.rgba.iter_mut().enumerate() {
            if i % 4 != 3 {
                *v = v.saturating_add((i % 5) as u8).saturating_sub(2);
            }
        }
        assert!(!d.accept(&noisy));
        assert!(d.accept(&b));
    }

    #[test]
    fn template_library_learns_and_matches() {
        let mut lib = TemplateLibrary::default();
        let a = synthetic(200, 200, 0.0, [0, 0, 0], Some((50, 50, [200, 60, 40])));
        let b = synthetic(200, 200, 0.0, [0, 0, 0], Some((120, 20, [30, 90, 220])));
        let r = PxRect { x: 40, y: 10, w: 140, h: 100 };
        lib.learn(&a.crop(&r), "charizard", "species");
        lib.learn(&b.crop(&r), "blastoise", "species");
        let m = lib.matches(&a.crop(&r), "species", 2);
        assert_eq!(m[0].0, "charizard");
        assert!(m[0].1 > m[1].1);
        assert!(lib.matches(&a.crop(&r), "weather", 2).is_empty(), "tipos separados");
    }

    #[test]
    fn analyze_with_layout_and_confirmation() {
        let lay = Layout {
            id: "t".into(),
            name: "fixture".into(),
            aspect: 16.0 / 9.0,
            language: "en".into(),
            validation: "user_calibrated".into(),
            regions: vec![
                Region { id: "opp0.hp".into(), kind: RegionKind::HpBar, rect: bar_rect() },
                Region { id: "opp0.sprite".into(), kind: RegionKind::Sprite, rect: Rect { x: 0.5, y: 0.5, w: 0.1, h: 0.1 } },
            ],
        };
        let f = synthetic(1280, 720, 64.0, [60, 200, 90], None);
        let r = analyze_frame(&f, &lay, &TemplateLibrary::default());
        assert!(r.aspect_ok);
        let hp = r.regions.iter().find(|x| x.id == "opp0.hp").unwrap();
        assert!(!hp.needs_confirmation);
        let sp = r.regions.iter().find(|x| x.id == "opp0.sprite").unwrap();
        assert!(sp.needs_confirmation, "sem template: exige confirmação");
        let wide = synthetic(1000, 1000, 64.0, [60, 200, 90], None);
        assert!(!analyze_frame(&wide, &lay, &TemplateLibrary::default()).aspect_ok);
        // Patch: sprite pendente; com correção do usuário aplica espécie e HP
        let sess = json!({"opponent": [], "mine": [], "field": {}});
        let p = to_session_patch(&sess, &r, &[], &json!({}));
        assert!(p["pending"].as_array().unwrap().iter().any(|x| x == "opp0.sprite"));
        let p2 = to_session_patch(&sess, &r, &[], &json!({"opp0.sprite": "kingambit"}));
        assert_eq!(p2["patch"]["opponent"][0]["species"], "kingambit");
        let s2 = json!({"opponent": p2["patch"]["opponent"], "mine": [], "field": {}});
        let p3 = to_session_patch(&s2, &r, &[], &json!({"opp0.sprite": "kingambit"}));
        assert!((p3["patch"]["opponent"][0]["hp_pct"].as_f64().unwrap() - 64.0).abs() < 1.5);
    }

    #[test]
    fn fuzzy_names_and_battle_text() {
        let ds = dataset();
        assert_eq!(match_name(ds, "Garch0mp", "species", None, 1)[0].id, "garchomp");
        assert_eq!(match_name(ds, "Earthquak", "move", None, 1)[0].id, "earthquake");
        assert!(similarity("Pokémon", "pokemon") > 0.99);
        let pats = TextPatterns::builtin_en();
        let lines = vec![
            "The opposing Kingambit used Sucker Punch!".to_string(),
            "Garchornp used Earthquake!".to_string(),
            "It started to rain!".into(),
            "lixo ilegível".into(),
        ];
        let ev = parse_battle_text(ds, &lines, &pats, None);
        assert_eq!(ev.len(), 3);
        assert_eq!((ev[0].event.as_str(), ev[0].side.as_str()), ("move", "opp"));
        assert_eq!(ev[0].resolved[1].1.id, "suckerpunch");
        assert_eq!(ev[1].side, "self");
        assert_eq!(ev[1].resolved[0].1.id, "garchomp");
        let sess = json!({"opponent": [{"species": "kingambit", "active_slot": 0, "hp_pct": 100.0, "revealed_moves": []}], "mine": [], "field": {}});
        let empty = FrameReading { width: 1, height: 1, aspect_ok: true, frame_hash: String::new(), regions: vec![], warnings: vec![] };
        let p = to_session_patch(&sess, &empty, &ev, &json!({}));
        assert_eq!(p["patch"]["opponent"][0]["revealed_moves"][0], "suckerpunch");
        assert_eq!(p["patch"]["field"]["weather"], "Rain");
    }

    #[test]
    fn png_roundtrip_and_rgba_stride() {
        let f = synthetic(320, 180, 50.0, [60, 200, 90], None);
        let img = image::RgbaImage::from_raw(f.w, f.h, f.rgba.clone()).unwrap();
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let d = Frame::decode(buf.get_ref()).unwrap();
        assert_eq!((d.w, d.h), (320, 180));
        assert_eq!(dhash(&d), dhash(&f));
        let mut padded = Vec::new();
        for y in 0..f.h as usize {
            padded.extend_from_slice(&f.rgba[y * 1280..(y + 1) * 1280]);
            padded.extend_from_slice(&[0u8; 64]);
        }
        let s = Frame::from_rgba(320, 180, 1280 + 64, &padded).unwrap();
        assert_eq!(s.rgba, f.rgba);
        assert!(Frame::decode(b"not an image").is_err());
    }

    #[test]
    fn sequence_smoothing_and_skips() {
        let lay = Layout {
            id: "t".into(),
            name: "f".into(),
            aspect: 16.0 / 9.0,
            language: "en".into(),
            validation: "user_calibrated".into(),
            regions: vec![Region { id: "opp0.hp".into(), kind: RegionKind::HpBar, rect: bar_rect() }],
        };
        let mut s = SequenceAnalyzer::default();
        let lib = TemplateLibrary::default();
        let a = synthetic(640, 360, 90.0, [60, 200, 90], None);
        assert!(s.push(&a, &lay, &lib).is_some());
        assert!(s.push(&a, &lay, &lib).is_none());
        let b = synthetic(640, 360, 40.0, [230, 200, 40], Some((400, 200, [10, 200, 200])));
        assert!(s.push(&b, &lay, &lib).is_some());
        assert_eq!((s.processed, s.skipped), (2, 1));
    }
}
