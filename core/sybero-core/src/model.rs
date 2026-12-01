//! Tipos fundamentais: tipos elementais, atributos, naturezas, status, clima e terreno.
//! Desenvolvido por Marcelo de Oliveira Lima

use serde::{Deserialize, Serialize};

pub const TYPE_COUNT: usize = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Type {
    Normal,
    Fire,
    Water,
    Electric,
    Grass,
    Ice,
    Fighting,
    Poison,
    Ground,
    Flying,
    Psychic,
    Bug,
    Rock,
    Ghost,
    Dragon,
    Dark,
    Steel,
    Fairy,
}

impl Type {
    pub const ALL: [Type; TYPE_COUNT] = [
        Type::Normal,
        Type::Fire,
        Type::Water,
        Type::Electric,
        Type::Grass,
        Type::Ice,
        Type::Fighting,
        Type::Poison,
        Type::Ground,
        Type::Flying,
        Type::Psychic,
        Type::Bug,
        Type::Rock,
        Type::Ghost,
        Type::Dragon,
        Type::Dark,
        Type::Steel,
        Type::Fairy,
    ];
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn parse(s: &str) -> Option<Type> {
        Type::ALL.iter().copied().find(|t| format!("{:?}", t).eq_ignore_ascii_case(s))
    }
    pub fn name(self) -> String {
        format!("{:?}", self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stat {
    Hp,
    Atk,
    Def,
    Spa,
    Spd,
    Spe,
}

impl Stat {
    pub const ALL: [Stat; 6] = [Stat::Hp, Stat::Atk, Stat::Def, Stat::Spa, Stat::Spd, Stat::Spe];
    pub fn parse(s: &str) -> Option<Stat> {
        Some(match s {
            "hp" => Stat::Hp,
            "atk" => Stat::Atk,
            "def" => Stat::Def,
            "spa" => Stat::Spa,
            "spd" => Stat::Spd,
            "spe" => Stat::Spe,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
pub struct Stats {
    pub hp: u16,
    pub atk: u16,
    pub def: u16,
    pub spa: u16,
    pub spd: u16,
    pub spe: u16,
}

impl Stats {
    pub fn get(&self, s: Stat) -> u16 {
        match s {
            Stat::Hp => self.hp,
            Stat::Atk => self.atk,
            Stat::Def => self.def,
            Stat::Spa => self.spa,
            Stat::Spd => self.spd,
            Stat::Spe => self.spe,
        }
    }
    pub fn set(&mut self, s: Stat, v: u16) {
        match s {
            Stat::Hp => self.hp = v,
            Stat::Atk => self.atk = v,
            Stat::Def => self.def = v,
            Stat::Spa => self.spa = v,
            Stat::Spd => self.spd = v,
            Stat::Spe => self.spe = v,
        }
    }
    pub fn total(&self) -> u32 {
        Stat::ALL.iter().map(|s| self.get(*s) as u32).sum()
    }
}

/// Estágios de alteração de atributos (-6..=+6), incluindo precisão e evasão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
pub struct Boosts {
    pub atk: i8,
    pub def: i8,
    pub spa: i8,
    pub spd: i8,
    pub spe: i8,
    pub accuracy: i8,
    pub evasion: i8,
}

impl Boosts {
    pub fn get(&self, s: Stat) -> i8 {
        match s {
            Stat::Atk => self.atk,
            Stat::Def => self.def,
            Stat::Spa => self.spa,
            Stat::Spd => self.spd,
            Stat::Spe => self.spe,
            Stat::Hp => 0,
        }
    }
    /// Aplica um delta; retorna a variação efetiva após o limite ±6.
    pub fn apply(&mut self, key: &str, delta: i8) -> i8 {
        let slot = match key {
            "atk" => &mut self.atk,
            "def" => &mut self.def,
            "spa" => &mut self.spa,
            "spd" => &mut self.spd,
            "spe" => &mut self.spe,
            "accuracy" => &mut self.accuracy,
            "evasion" => &mut self.evasion,
            _ => return 0,
        };
        let old = *slot;
        *slot = (old + delta).clamp(-6, 6);
        *slot - old
    }
    pub fn sum_positive(&self) -> i32 {
        [self.atk, self.def, self.spa, self.spd, self.spe].iter().map(|v| (*v).max(0) as i32).sum()
    }
    pub fn sum(&self) -> i32 {
        [self.atk, self.def, self.spa, self.spd, self.spe].iter().map(|v| *v as i32).sum()
    }
}

/// Multiplicador de estágio como fração (num, den).
pub fn stage_ratio(stage: i8) -> (u32, u32) {
    let s = stage.clamp(-6, 6) as i32;
    if s >= 0 {
        ((2 + s) as u32, 2)
    } else {
        (2, (2 - s) as u32)
    }
}

pub fn apply_stage(stat: u32, stage: i8) -> u32 {
    let (n, d) = stage_ratio(stage);
    stat * n / d
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Brn,
    Par,
    Psn,
    Tox,
    Slp,
    Frz,
}

impl Status {
    pub fn parse(s: &str) -> Option<Status> {
        Some(match s {
            "brn" => Status::Brn,
            "par" => Status::Par,
            "psn" => Status::Psn,
            "tox" => Status::Tox,
            "slp" => Status::Slp,
            "frz" => Status::Frz,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weather {
    Sun,
    Rain,
    Sand,
    Snow,
}

impl Weather {
    pub fn parse(s: &str) -> Option<Weather> {
        Some(match s.to_ascii_lowercase().as_str() {
            "sunnyday" | "sun" | "desolateland" => Weather::Sun,
            "raindance" | "rain" | "primordialsea" => Weather::Rain,
            "sandstorm" | "sand" => Weather::Sand,
            "snowscape" | "snow" | "hail" => Weather::Snow,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Terrain {
    Electric,
    Grassy,
    Psychic,
    Misty,
}

impl Terrain {
    pub fn parse(s: &str) -> Option<Terrain> {
        Some(match s.to_ascii_lowercase().as_str() {
            "electricterrain" | "electric" => Terrain::Electric,
            "grassyterrain" | "grassy" => Terrain::Grassy,
            "psychicterrain" | "psychic" => Terrain::Psychic,
            "mistyterrain" | "misty" => Terrain::Misty,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Physical,
    Special,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Singles,
    Doubles,
}

impl Format {
    pub fn active_slots(self) -> usize {
        match self {
            Format::Singles => 1,
            Format::Doubles => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_ratios() {
        assert_eq!(apply_stage(100, 1), 150);
        assert_eq!(apply_stage(100, -1), 66);
        assert_eq!(apply_stage(100, 6), 400);
        assert_eq!(apply_stage(100, -6), 25);
        let mut b = Boosts::default();
        assert_eq!(b.apply("atk", 8), 6);
        assert_eq!(b.apply("atk", 1), 0);
    }
    #[test]
    fn type_parse() {
        assert_eq!(Type::parse("fairy"), Some(Type::Fairy));
        assert_eq!(Type::parse("Stellar"), None);
    }
}
