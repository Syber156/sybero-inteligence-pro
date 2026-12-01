// Diálogo de escolha estruturada por slot (golpe/alvo/Mega ou troca) — registro de turnos e cenários de treino.
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../l10n/strings.dart';
import '../theme/tokens.g.dart';

/// Retorna {choices: [...], opp: String} ou null se cancelado. `s` segue o formato de Session do motor.
Future<Map<String, dynamic>?> pickChoices(BuildContext context, Map<String, dynamic> s, {bool askOpponent = true, String title = 'Registrar turno'}) {
  final st = AppScope.of(context);
  final sets = (s['team']['sets'] as List).cast<Map<String, dynamic>>();
  final mine = (s['mine'] as List).cast<Map<String, dynamic>>();
  final doubles = s['format'] == 'doubles';
  final active = mine.where((m) => m['active_slot'] != null && (m['hp_pct'] as num) > 0).toList()..sort((a, b) => (a['active_slot'] as int).compareTo(b['active_slot'] as int));
  final bench = mine.where((m) => m['active_slot'] == null && m['brought'] == true && (m['hp_pct'] as num) > 0).toList();
  final opp = (s['opponent'] as List).cast<Map<String, dynamic>>();
  final choices = <int, Map<String, dynamic>>{
    for (final a in active) a['active_slot'] as int: {'slot': a['active_slot'], 'kind': 'move', 'move_id': (sets[a['index']]['moves'] as List).first, 'target': null, 'switch_species': null, 'mega': false}
  };
  final oppCtrl = TextEditingController();
  return showDialog<Map<String, dynamic>>(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, set) => AlertDialog(
    title: Text(title),
    content: SizedBox(width: 560, child: active.isEmpty ? const Text('Nenhum Pokémon ativo informado.') : Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
      for (final a in active) () {
        final slot = a['active_slot'] as int;
        final c = choices[slot]!;
        final moves = List<String>.from(sets[a['index']]['moves']);
        final opts = <String, String>{for (final m in moves) 'move:$m': st.moveName(m), for (final b in bench) 'switch:${sets[b['index']]['species']}': 'Trocar por ${st.speciesName(sets[b['index']]['species'])}'};
        final cur = c['kind'] == 'switch' ? 'switch:${c['switch_species']}' : 'move:${c['move_id']}';
        return Padding(padding: const EdgeInsets.only(bottom: SySpace.s12), child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
          SizedBox(width: 120, child: Text('${st.speciesName(sets[a['index']]['species'])} (ativo ${slot + 1})')),
          SizedBox(width: 220, child: DropdownButtonFormField<String>(initialValue: opts.containsKey(cur) ? cur : null, decoration: const InputDecoration(labelText: 'Ação'),
              items: opts.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(),
              onChanged: (v) => set(() {
                final parts = v!.split(':');
                if (parts[0] == 'switch') { c['kind'] = 'switch'; c['switch_species'] = parts[1]; c['move_id'] = null; } else { c['kind'] = 'move'; c['move_id'] = parts[1]; c['switch_species'] = null; }
              }))),
          if (doubles && c['kind'] == 'move') SizedBox(width: 160, child: DropdownButtonFormField<String>(initialValue: c['target'] == null ? 'auto' : '${c['target'][0]}:${c['target'][1]}', decoration: const InputDecoration(labelText: 'Alvo'),
              items: [const DropdownMenuItem(value: 'auto', child: Text('Automático')),
                for (final o in opp.where((o) => o['active_slot'] != null)) DropdownMenuItem(value: '1:${o['active_slot']}', child: Text(st.speciesName(o['species']))),
                if (active.length > 1) DropdownMenuItem(value: '0:${1 - slot}', child: const Text('Aliado'))],
              onChanged: (v) => set(() => c['target'] = v == 'auto' ? null : v!.split(':').map(int.parse).toList()))),
          if (c['kind'] == 'move') FilterChip(label: const Text('Mega'), selected: c['mega'] == true, onSelected: (v) => set(() => c['mega'] = v)),
        ]));
      }(),
      if (askOpponent) TextField(controller: oppCtrl, decoration: const InputDecoration(labelText: 'Ações adversárias observadas (texto livre)')),
    ])),
    actions: [
      TextButton(onPressed: () => Navigator.pop(ctx), child: Text(S.t('common.cancel'))),
      FilledButton(onPressed: active.isEmpty ? null : () => Navigator.pop(ctx, {'choices': choices.values.toList(), 'opp': oppCtrl.text.trim()}), child: Text(S.t('common.save'))),
    ],
  )));
}

/// Texto legível de uma lista de escolhas.
String choicesLabel(AppState st, Map<String, dynamic> s, List choices) {
  final sets = (s['team']['sets'] as List);
  final mine = (s['mine'] as List);
  return choices.map((c) {
    final m = mine.firstWhere((x) => x['active_slot'] == c['slot'], orElse: () => null);
    final who = m == null ? 'Slot ${c['slot'] + 1}' : st.speciesName(sets[m['index']]['species']);
    return c['kind'] == 'switch' ? '$who: trocar por ${st.speciesName(c['switch_species'])}' : '$who: ${c['mega'] == true ? '[Mega] ' : ''}${st.moveName(c['move_id'])}';
  }).join(' + ');
}
