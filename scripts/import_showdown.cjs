// Sybero Inteligence Pro — importador de dados de referência (Pokémon Showdown, licença MIT).
// Desenvolvido por Marcelo de Oliveira Lima
//
// Uso: node scripts/import_showdown.cjs <node_modules_dir> <mod> <out.json>
// Ex.: npm i pokemon-showdown@0.11.11 && node scripts/import_showdown.cjs ./node_modules champions data/champions/dataset.json
// Os dados gerados são REFERÊNCIA NÃO VERIFICADA oficialmente para Pokémon Champions.
'use strict';
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');

const [nm, mod = 'champions', out = 'data/champions/dataset.json'] = process.argv.slice(2);
if (!nm) { console.error('uso: import_showdown.cjs <node_modules> [mod] [out]'); process.exit(2); }
const psPath = path.join(path.resolve(nm), 'pokemon-showdown');
const pkg = JSON.parse(fs.readFileSync(path.join(psPath, 'package.json'), 'utf8'));
const { Dex } = require(psPath);
const d = Dex.mod(mod);

const legal = (x) => !x.isNonstandard;
const SID = (s) => s.id;

const species = d.species.all().filter((s) => legal(s) && s.tier !== 'Illegal').map((s) => ({
  id: s.id, name: s.name, base_species: Dex.toID(s.baseSpecies), forme: s.forme || null,
  types: s.types, base: s.baseStats, abilities: Object.values(s.abilities).map(Dex.toID),
  weight_kg: s.weightkg, tier: s.tier, doubles_tier: s.doublesTier || null,
  is_mega: !!s.isMega, required_item: s.requiredItem ? Dex.toID(s.requiredItem) : null,
  tags: s.tags || [],
}));
const speciesIds = new Set(species.map(SID));

const moves = d.moves.all().filter(legal).map((m) => ({
  id: m.id, name: m.name, type: m.type, category: m.category, bp: m.basePower,
  acc: m.accuracy === true ? null : m.accuracy, priority: m.priority, pp: m.pp, target: m.target,
  flags: Object.keys(m.flags || {}).sort(),
  crit_ratio: m.critRatio || 1, will_crit: !!m.willCrit,
  multihit: m.multihit == null ? null : (Array.isArray(m.multihit) ? m.multihit : [m.multihit, m.multihit]),
  drain: m.drain || null, recoil: m.recoil || null, heal: m.heal || null,
  status: m.status || null, volatile: m.volatileStatus || null,
  boosts: m.boosts || null, self_boosts: (m.self && m.self.boosts) || null,
  secondary: (m.secondaries || []).map((s) => ({ chance: s.chance || 100, status: s.status || null,
    volatile: s.volatileStatus || null, boosts: s.boosts || null, self_boosts: (s.self && s.self.boosts) || null })),
  weather: m.weather || null, terrain: m.terrain || null, side_condition: m.sideCondition || null,
  pseudo_weather: m.pseudoWeather || null, ohko: !!m.ohko, force_switch: !!m.forceSwitch,
  self_switch: !!m.selfSwitch, breaks_protect: !!m.breaksProtect, stalling: !!m.stallingMove,
  ignore_immunity: !!m.ignoreImmunity, override_offensive_stat: m.overrideOffensiveStat || null,
  override_defensive_stat: m.overrideDefensiveStat || null,
  has_custom_bp: typeof m.basePowerCallback === 'function', short_desc: m.shortDesc || '',
}));
const moveIds = new Set(moves.map(SID));

const abilities = d.abilities.all().filter(legal).filter((a) => a.id !== 'noability')
  .map((a) => ({ id: a.id, name: a.name, short_desc: a.shortDesc || '' }));
const items = d.items.all().filter(legal).map((i) => ({
  id: i.id, name: i.name,
  // mapa espécie-base -> forma Mega
  mega_stone: i.megaStone ? (typeof i.megaStone === 'string'
    ? { [Dex.toID(i.megaEvolves)]: Dex.toID(i.megaStone) }
    : Object.fromEntries(Object.entries(i.megaStone).map(([k, v]) => [Dex.toID(k), Dex.toID(v)]))) : null,
  short_desc: i.shortDesc || '',
}));

// Learnsets: espécie, forma-base e pré-evoluções (moves legais no mod).
const learnsets = {};
const lsOf = (id) => { const e = d.data.Learnsets[id]; return (e && e.learnset) ? Object.keys(e.learnset) : []; };
for (const s of species) {
  const set = new Set();
  let cur = d.species.get(s.id); const seen = new Set();
  while (cur && cur.exists && !seen.has(cur.id)) {
    seen.add(cur.id);
    lsOf(cur.id).forEach((m) => set.add(m));
    const nxt = cur.changesFrom || (cur.baseSpecies !== cur.name ? cur.baseSpecies : null) || cur.prevo;
    cur = nxt ? d.species.get(nxt) : null;
  }
  learnsets[s.id] = [...set].filter((m) => moveIds.has(m)).sort();
}

const natures = d.natures.all().map((n) => ({ id: n.id, name: n.name, plus: n.plus || null, minus: n.minus || null }));
const types = d.types.all().filter((t) => !t.isNonstandard).map((t) => t.name);
const typechart = {};
for (const def of types) { // multiplicador atacante -> defensor
  for (const atk of types) {
    const code = d.types.get(def).damageTaken[atk];
    const mult = code === 3 ? 0 : code === 1 ? 2 : code === 2 ? 0.5 : 1;
    (typechart[atk] = typechart[atk] || {})[def] = mult;
  }
}

const body = { species, moves, abilities, items, natures, types, typechart, learnsets };
const json = JSON.stringify(body);
const meta = {
  schema_version: 1,
  dataset_id: `showdown-${mod}-${pkg.version}`,
  source: `Pokémon Showdown (npm pokemon-showdown@${pkg.version}, mod '${mod}')`,
  source_license: pkg.license,
  source_version: pkg.version,
  generated_at: new Date().toISOString(),
  regulation: mod,
  validation: 'reference_unverified',
  notes: 'Dados de referência comunitária; não validados contra fontes oficiais do Pokémon Champions.',
  sha256: crypto.createHash('sha256').update(json).digest('hex'),
  counts: { species: species.length, moves: moves.length, abilities: abilities.length, items: items.length },
};
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, JSON.stringify({ meta, ...body }));
console.log(JSON.stringify(meta.counts), meta.sha256.slice(0, 12), out);
