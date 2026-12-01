// Calculadoras: dano, velocidade e tipos (mesmo motor matemático da batalha).
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';
import 'teams.dart';

class CalcScreen extends StatefulWidget {
  const CalcScreen({super.key});
  @override
  State<CalcScreen> createState() => _CalcScreenState();
}

class _CalcScreenState extends State<CalcScreen> with SingleTickerProviderStateMixin {
  late final TabController tab = TabController(length: 3, vsync: this);
  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        TabBar(controller: tab, isScrollable: true, tabAlignment: TabAlignment.start, tabs: const [Tab(text: 'Dano'), Tab(text: 'Velocidade'), Tab(text: 'Tipos')]),
        Expanded(child: TabBarView(controller: tab, children: const [_Damage(), _Speed(), _Types()])),
      ]);
}

class _Damage extends StatefulWidget {
  const _Damage();
  @override
  State<_Damage> createState() => _DamageState();
}

class _DamageState extends State<_Damage> {
  PSet atk = PSet(), def = PSet();
  String move = '', format = 'doubles';
  double defHp = 100;
  Map<String, dynamic> field = {'weather': null, 'terrain': null, 'spread': false, 'reflect': false, 'light_screen': false, 'helping_hand': false};
  Map<String, int> atkBoost = {'atk': 0, 'spa': 0}, defBoost = {'def': 0, 'spd': 0};
  bool crit = false;
  Map<String, dynamic>? res;
  String? err;

  Future<void> _calc() async {
    try {
      final r = await Native.call('calc.damage', {'format': format, 'move': move, 'field': {...field, 'doubles': format == 'doubles'},
        'attacker': {'set': atk.toJson(), 'boosts': {...atkBoost, 'def': 0, 'spd': 0, 'spe': 0, 'accuracy': 0, 'evasion': 0}},
        'defender': {'set': def.toJson(), 'hp_pct': defHp, 'boosts': {...defBoost, 'atk': 0, 'spa': 0, 'spe': 0, 'accuracy': 0, 'evasion': 0}}});
      setState(() { res = Map<String, dynamic>.from(r); err = null; });
    } catch (e) { setState(() => err = e.toString()); }
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      Panel(title: 'Atacante', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SetEditor(set: atk, onChanged: (s) => setState(() => atk = s)),
        Row(children: [for (final k in ['atk', 'spa']) _stage(k.toUpperCase(), atkBoost, k)]),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Defensor', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SetEditor(set: def, onChanged: (s) => setState(() => def = s)),
        Row(children: [for (final k in ['def', 'spd']) _stage(k.toUpperCase(), defBoost, k),
          const SizedBox(width: SySpace.s16), const Text('HP atual'), SizedBox(width: 200, child: Slider(value: defHp, min: 1, max: 100, label: '${defHp.round()}%', divisions: 99, onChanged: (v) => setState(() => defHp = v))), Text('${defHp.round()}%', style: mono(context))]),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Golpe e campo', child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        PickField(label: 'Golpe', value: move, options: {for (final m in atk.moves.where((m) => m.isNotEmpty)) m: st.moveName(m)}, onChanged: (v) => setState(() => move = v)),
        SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))], selected: {format}, onSelectionChanged: (v) => setState(() => format = v.first)),
        SizedBox(width: 120, child: DropdownButtonFormField<String?>(initialValue: field['weather'], decoration: const InputDecoration(labelText: 'Clima'),
            items: const [DropdownMenuItem(value: null, child: Text('—')), DropdownMenuItem(value: 'Sun', child: Text('Sol')), DropdownMenuItem(value: 'Rain', child: Text('Chuva')), DropdownMenuItem(value: 'Sand', child: Text('Areia')), DropdownMenuItem(value: 'Snow', child: Text('Neve'))],
            onChanged: (v) => setState(() => field['weather'] = v))),
        SizedBox(width: 130, child: DropdownButtonFormField<String?>(initialValue: field['terrain'], decoration: const InputDecoration(labelText: 'Terreno'),
            items: const [DropdownMenuItem(value: null, child: Text('—')), DropdownMenuItem(value: 'Electric', child: Text('Elétrico')), DropdownMenuItem(value: 'Grassy', child: Text('Grama')), DropdownMenuItem(value: 'Psychic', child: Text('Psíquico')), DropdownMenuItem(value: 'Misty', child: Text('Névoa'))],
            onChanged: (v) => setState(() => field['terrain'] = v))),
        for (final k in ['spread', 'reflect', 'light_screen', 'helping_hand']) FilterChip(label: Text({'spread': 'Golpe em área', 'reflect': 'Reflect', 'light_screen': 'Light Screen', 'helping_hand': 'Helping Hand'}[k]!), selected: field[k] == true, onSelected: (v) => setState(() => field[k] = v)),
        FilledButton(onPressed: move.isEmpty || atk.species.isEmpty || def.species.isEmpty ? null : _calc, child: const Text('Calcular')),
      ])),
      const SizedBox(height: SySpace.s12),
      if (err != null) Banner2.error(context, err!),
      if (res != null) _result(res!),
    ]);
  }

  Widget _stage(String label, Map<String, int> m, String k) => Padding(padding: const EdgeInsets.only(right: SySpace.s12, top: SySpace.s8), child: Row(mainAxisSize: MainAxisSize.min, children: [
        Text('$label '), IconButton(icon: const Icon(Icons.remove, size: 14), onPressed: () => setState(() => m[k] = (m[k]! - 1).clamp(-6, 6))),
        Text('${m[k]! >= 0 ? '+' : ''}${m[k]}', style: mono(context)), IconButton(icon: const Icon(Icons.add, size: 14), onPressed: () => setState(() => m[k] = (m[k]! + 1).clamp(-6, 6))),
      ]));

  Widget _result(Map<String, dynamic> r) {
    final ko = List<num>.from(r['ko']['by_hits']);
    return Panel(title: 'Resultado', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      if (r['supported'] != true) Banner2.warn(context, (r['notes'] as List).join('; ')),
      Text('${r['min']}–${r['max']} HP  (${r['min_pct']}–${r['max_pct']}%)', style: mono(context, size: 20, weight: FontWeight.w600)),
      KV('Efetividade', '×${r['effectiveness']}'),
      KV('Precisão', pct((r['accuracy'] as num) * 100)),
      KV('Chance de crítico', '${((r['crit_chance'] as num) * 100).toStringAsFixed(1)}%'),
      KV('Dano esperado', (r['expected'] as num).toStringAsFixed(1)),
      for (var i = 0; i < ko.length; i++) KV('KO em ${i + 1} uso(s)', '${(ko[i] * 100).toStringAsFixed(1)}%'),
      KV('Rolagens', (r['rolls'] as List).join(' ')),
      KV('Rolagens (crítico)', (r['crit_rolls'] as List).join(' ')),
      for (final n in r['notes']) Text('Nota: $n', style: Theme.of(context).textTheme.bodySmall),
      Text('Probabilidades calculadas pela distribuição exata das 16 rolagens, precisão e críticos.', style: Theme.of(context).textTheme.bodySmall),
    ]));
  }
}

class _Speed extends StatefulWidget {
  const _Speed();
  @override
  State<_Speed> createState() => _SpeedState();
}

class _SpeedState extends State<_Speed> {
  final rows = <Map<String, dynamic>>[{'id': 'A', 'priority': 0, 'stat': 100, 'stage': 0, 'item': null, 'ability': '', 'paralyzed': false, 'tailwind': false}];
  bool trickRoom = false;
  String weather = '';
  List<dynamic> order = [];
  String rangeSpecies = '';
  Map<String, dynamic>? range;
  int mine = 100;

  Future<void> _calc() async {
    order = await Native.call('calc.speed', {'trick_room': trickRoom, 'entries': [for (final r in rows) [r['id'], r['priority'], {...r, 'weather': weather.isEmpty ? null : weather}]]}) as List;
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      Panel(title: 'Ordem de ações', actions: [TextButton(onPressed: () => setState(() => rows.add({'id': String.fromCharCode(65 + rows.length), 'priority': 0, 'stat': 100, 'stage': 0, 'item': null, 'ability': '', 'paralyzed': false, 'tailwind': false})), child: const Text('+ Pokémon'))],
          child: Column(children: [
        for (final r in rows) Padding(padding: const EdgeInsets.only(bottom: SySpace.s8), child: Wrap(spacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
          SizedBox(width: 90, child: TextFormField(initialValue: r['id'], decoration: const InputDecoration(labelText: 'Nome'), onChanged: (v) => r['id'] = v)),
          SizedBox(width: 90, child: TextFormField(initialValue: '${r['stat']}', decoration: const InputDecoration(labelText: 'Speed'), onChanged: (v) => r['stat'] = int.tryParse(v) ?? 0)),
          SizedBox(width: 80, child: TextFormField(initialValue: '${r['stage']}', decoration: const InputDecoration(labelText: 'Estágio'), onChanged: (v) => r['stage'] = (int.tryParse(v) ?? 0).clamp(-6, 6))),
          SizedBox(width: 80, child: TextFormField(initialValue: '${r['priority']}', decoration: const InputDecoration(labelText: 'Prioridade'), onChanged: (v) => r['priority'] = int.tryParse(v) ?? 0)),
          PickField(label: 'Item', value: r['item'] ?? '', options: st.itemNames, width: 160, onChanged: (v) => r['item'] = v.isEmpty ? null : v),
          PickField(label: 'Habilidade', value: r['ability'], options: st.abilityNames, width: 160, onChanged: (v) => r['ability'] = v),
          FilterChip(label: const Text('Paralisado'), selected: r['paralyzed'], onSelected: (v) => setState(() => r['paralyzed'] = v)),
          FilterChip(label: const Text('Tailwind'), selected: r['tailwind'], onSelected: (v) => setState(() => r['tailwind'] = v)),
        ])),
        Row(children: [
          FilterChip(label: const Text('Trick Room'), selected: trickRoom, onSelected: (v) => setState(() => trickRoom = v)),
          const SizedBox(width: SySpace.s8),
          SizedBox(width: 120, child: DropdownButtonFormField<String>(initialValue: weather, decoration: const InputDecoration(labelText: 'Clima'),
              items: const [DropdownMenuItem(value: '', child: Text('—')), DropdownMenuItem(value: 'Sun', child: Text('Sol')), DropdownMenuItem(value: 'Rain', child: Text('Chuva')), DropdownMenuItem(value: 'Sand', child: Text('Areia')), DropdownMenuItem(value: 'Snow', child: Text('Neve'))],
              onChanged: (v) => weather = v ?? '')),
          const Spacer(),
          FilledButton(onPressed: _calc, child: const Text('Ordenar')),
        ]),
        for (final o in order) KV('${o['position'] + 1}. ${o['id']}', 'velocidade ${o['speed']} · prioridade ${o['priority']}${o['tie_group'] != null ? ' · EMPATE (50%)' : ''}'),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Velocidade desconhecida do adversário', child: Wrap(spacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        PickField(label: 'Espécie adversária', value: rangeSpecies, options: speciesOptions(st), onChanged: (v) => rangeSpecies = v),
        SizedBox(width: 110, child: TextFormField(initialValue: '$mine', decoration: const InputDecoration(labelText: 'Minha Speed'), onChanged: (v) => mine = int.tryParse(v) ?? 0)),
        OutlinedButton(onPressed: () async { range = Map<String, dynamic>.from(await Native.call('calc.speed_range', {'species': rangeSpecies, 'mine': mine, 'trick_room': trickRoom})); setState(() {}); }, child: const Text('Comparar')),
        if (range != null) Text('Faixa ${range!['min']}–${range!['max']} (sem modificadores) · ${range!['verdict']}', style: mono(context)),
      ])),
    ]);
  }
}

class _Types extends StatefulWidget {
  const _Types();
  @override
  State<_Types> createState() => _TypesState();
}

class _TypesState extends State<_Types> {
  final sel = <String>{};
  Map<String, dynamic>? r;
  Future<void> _calc() async { r = Map<String, dynamic>.from(await Native.call('calc.types', {'types': sel.toList()})); setState(() {}); }
  @override
  Widget build(BuildContext context) => ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
        Panel(title: 'Selecione até 2 tipos', child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
          for (final t in allTypes) FilterChip(label: Text(t), selected: sel.contains(t), onSelected: (v) { setState(() { if (v && sel.length < 2) { sel.add(t); } else { sel.remove(t); } }); _calc(); }),
        ])),
        const SizedBox(height: SySpace.s12),
        if (r != null && sel.isNotEmpty) Panel(title: 'Defesa', child: Wrap(spacing: SySpace.s16, runSpacing: SySpace.s8, children: [
          for (final g in [[4, 'Fraqueza ×4'], [2, 'Fraqueza ×2'], [0.5, 'Resiste ×½'], [0.25, 'Resiste ×¼'], [0, 'Imune']])
            SizedBox(width: 220, child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(g[1] as String, style: Theme.of(context).textTheme.bodySmall),
              Wrap(children: [for (final x in r!['defensive']) if (x['multiplier'] == g[0]) TypeBadge(x['attacking'])]),
            ])),
        ])),
        const SizedBox(height: SySpace.s12),
        if (r != null) for (final o in r!['offensive']) Panel(title: 'Ataque ${o['attacking']}', child: Wrap(children: [
          for (final v in o['vs']) if (v[1] != 1) Padding(padding: const EdgeInsets.only(right: SySpace.s8, bottom: 4), child: Text('${v[0]} ×${v[1]}', style: mono(context, color: v[1] > 1 ? context.sy.success : context.sy.dangerText))),
        ])),
      ]);
}
