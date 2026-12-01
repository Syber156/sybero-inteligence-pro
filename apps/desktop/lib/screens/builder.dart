// Team Builder: modos, arquétipos, obrigatórios/proibidos e múltiplas composições.
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';
import 'teams.dart';

const _modes = {'balanced': 'Equilibrado (maior variedade)', 'meta': 'Melhor do meta', 'inventory': 'Somente meu inventário', 'required': 'Com obrigatórios',
  'acquire': 'Com sugestões de aquisição', 'anti_archetype': 'Contra arquétipo'};
const _archs = {'': 'Livre', 'balance': 'Balance', 'hyper_offense': 'Hyper Offense', 'bulky_offense': 'Bulky Offense', 'stall': 'Stall', 'rain': 'Rain', 'sun': 'Sun', 'sand': 'Sand',
  'trick_room': 'Trick Room', 'anti_meta': 'Anti-Meta', 'hybrid': 'Híbrido'};

class BuilderScreen extends StatefulWidget {
  const BuilderScreen({super.key});
  @override
  State<BuilderScreen> createState() => _BuilderScreenState();
}

class _BuilderScreenState extends State<BuilderScreen> {
  String format = 'doubles', mode = 'balanced', arch = '';
  String required = '', banned = '';
  List<dynamic> results = [];

  Future<void> _build() async {
    final st = AppScope.of(context);
    final req = {
      'mode': mode, 'archetype': arch.isEmpty ? null : arch, 'results': 3, 'seed': DateTime.now().millisecondsSinceEpoch % 100000,
      'required': required.split(',').map((e) => e.trim()).where((e) => e.isNotEmpty).toList(),
      'banned': banned.split(',').map((e) => e.trim()).where((e) => e.isNotEmpty).toList(),
      'beam_width': st.profile == 'performance' ? 10 : st.profile == 'balanced' ? 6 : 3,
    };
    final r = await st.run('Construindo times', () async => await Native.call('team.build', {'format': format, 'request': req}));
    if (r != null) setState(() => results = r as List);
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader('Team Builder', subtitle: 'Busca em feixe + busca local sobre candidatos legais. Nenhum time é universalmente perfeito.'),
      Panel(title: 'Parâmetros', child: Wrap(spacing: SySpace.s12, runSpacing: SySpace.s12, crossAxisAlignment: WrapCrossAlignment.center, children: [
        SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))],
            selected: {format}, onSelectionChanged: (v) => setState(() => format = v.first)),
        SizedBox(width: 260, child: DropdownButtonFormField<String>(initialValue: mode, decoration: const InputDecoration(labelText: 'Modo'),
            items: _modes.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) => setState(() => mode = v!))),
        SizedBox(width: 180, child: DropdownButtonFormField<String>(initialValue: arch, decoration: const InputDecoration(labelText: 'Arquétipo'),
            items: _archs.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) => setState(() => arch = v!))),
        SizedBox(width: 260, child: TextField(decoration: const InputDecoration(labelText: 'Obrigatórios (ids, vírgula)'), onChanged: (v) => required = v)),
        SizedBox(width: 260, child: TextField(decoration: const InputDecoration(labelText: 'Proibidos (ids, vírgula)'), onChanged: (v) => banned = v)),
        FilledButton(onPressed: st.busy ? null : _build, child: const Text('Gerar composições')),
      ])),
      if (st.busy) const Padding(padding: EdgeInsets.only(top: SySpace.s8), child: LinearProgressIndicator(minHeight: 2)),
      const SizedBox(height: SySpace.s12),
      if (results.isEmpty) const Panel(child: EmptyState('Configure os parâmetros e gere composições.', icon: Icons.auto_awesome_mosaic_outlined)),
      for (final t in results) Padding(padding: const EdgeInsets.only(bottom: SySpace.s12), child: _teamCard(st, Map<String, dynamic>.from(t))),
    ]);
  }

  Widget _teamCard(AppState st, Map<String, dynamic> t) => Panel(
        title: 'Composição · ${t['score']['total']} (${t['score']['grade']})',
        actions: [FilledButton(onPressed: () async {
          await Native.call('team.save', {'name': 'Builder ${_archs[arch] ?? ''} ${t['score']['total']}', 'format': format, 'members': t['members'], 'note': 'Gerado pelo Team Builder'});
          if (mounted) ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('Time salvo em Meus times')));
        }, child: const Text('Salvar time'))],
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          DataTable(columnSpacing: 14, columns: const [DataColumn(label: Text('Pokémon')), DataColumn(label: Text('Habilidade')), DataColumn(label: Text('Item')), DataColumn(label: Text('Natureza')),
            DataColumn(label: Text('SP (HP/Atk/Def/SpA/SpD/Spe)')), DataColumn(label: Text('Golpes')), DataColumn(label: Text('Função'))], rows: [
            for (var i = 0; i < (t['members'] as List).length; i++) () {
              final m = t['members'][i]; final sp = m['sp'];
              return DataRow(cells: [
                DataCell(Text(st.speciesName(m['species']))), DataCell(Text(st.abilityNames[m['ability']] ?? m['ability'])),
                DataCell(Text(st.itemNames[m['item']] ?? (m['item'] ?? '—'))), DataCell(Text(st.natureNames[m['nature']] ?? m['nature'])),
                DataCell(Text('${sp['hp']}/${sp['atk']}/${sp['def']}/${sp['spa']}/${sp['spd']}/${sp['spe']}', style: mono(context))),
                DataCell(Text((m['moves'] as List).map((x) => st.moveName(x)).join(', '))), DataCell(Text(t['roles'][i])),
              ]);
            }(),
          ]),
          const SizedBox(height: SySpace.s8),
          Text('Leads recomendadas: ${(t['leads'] as List).join(' + ')}', style: Theme.of(context).textTheme.bodySmall),
          if ((t['threats'] as List).isNotEmpty) Text('Ameaças do meta: ${(t['threats'] as List).map((x) => st.speciesName(x)).join(', ')}', style: Theme.of(context).textTheme.bodySmall),
          if ((t['acquisitions'] as List).isNotEmpty) Text('Aquisições sugeridas: ${(t['acquisitions'] as List).map((x) => st.speciesName(x)).join(', ')}', style: Theme.of(context).textTheme.bodySmall),
          for (final i in t['issues']) Text('• ${i['message']}', style: TextStyle(color: context.sy.dangerText)),
          const SizedBox(height: SySpace.s8),
          ScorePanel(score: Map<String, dynamic>.from(t['score'])),
        ]),
      );
}
