//! Identidade centralizada (fonte única: shared/brand/brand.json).
//! Desenvolvido por Marcelo de Oliveira Lima

pub const BRAND_JSON: &str = include_str!("../../../shared/brand/brand.json");
pub const NAME: &str = "Sybero Inteligence Pro";
pub const SLOGAN: &str = "Competitive Battle Analytics";

#[cfg(test)]
mod tests {
    #[test]
    fn brand_consistent() {
        let v: serde_json::Value = serde_json::from_str(super::BRAND_JSON).unwrap();
        assert_eq!(v["name"], super::NAME);
        assert_eq!(v["slogan"], super::SLOGAN);
        assert_eq!(v["android_application_id"], "com.sybero.inteligencepro");
    }
}
