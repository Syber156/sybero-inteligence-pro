# Formato de dataset de meta (schema 1)

Importação: Desktop → Meta atual (arquivo) ou API `meta.import {json, strict}`. Validação: espécies, golpes (learnset) e itens devem existir no dataset ativo; frequências em [0,1]. Dados de formatos/regulamentos/períodos diferentes nunca são combinados.

```json
{
  "meta": {
    "schema_version": 1, "source": "Nome da fonte autorizada", "source_url": "https://...",
    "collected_at": "2026-11-30", "format": "doubles", "regulation": "champions",
    "period": "2026-11", "rating_bracket": "1500+", "sample_size": 12000, "quality": "verified"
  },
  "pokemon": {
    "Incineroar": { "usage": 0.41, "win_rate": 0.52,
      "moves": [["Fake Out", 0.95]], "items": [["Sitrus Berry", 0.4]], "abilities": [["Intimidate", 0.99]],
      "natures": [["Careful", 0.5]], "spreads": [[{"hp":32,"atk":0,"def":2,"spa":0,"spd":32,"spe":0}, 0.3]],
      "teammates": [["Garchomp", 0.2]], "lead_rate": 0.6 }
  },
  "archetypes": [{ "id": "rain", "name": "Rain", "share": 0.12, "core": ["pelipper", "basculegion"] }]
}
```
`quality`: `verified` | `community` | `manual_import` | `fixture` (fixtures nunca devem ser usadas como dados reais).
