// Meus times: editor, legalidade, avaliação, cobertura, matchups, otimizador e versões.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:convert';
import 'dart:io';
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';

const _types = ['Normal', 'Fire', 'Water', 'Electric', 'Grass', 'Ice', 'Fighting', 'Poison', 'Ground', 'Flying', 'Psychic', 'Bug', 'Rock', 'Ghost', 'Dragon', 'Dark', 'Steel', 'Fairy'];

class TeamsScreen extends StatefulWidget {
  const TeamsScreen({super.key});
  @override
  State<TeamsScreen> createState() => _TeamsScreenState();
}

class _TeamsScreenState extends State<TeamsScreen> {
  List<dynamic> teams = [];
  String? id;
  String name = 'Novo time';
  String format = 'doubles';
  List<PSet> members = [];
  int sel = 0;
  List<dynamic> issues = [];
  Map<String, dynamic>? score, types;
  List<dynamic> matchups = [];
  String matchupInput = '';

  @override
  void initState() { super.initState(); _reload(); }

  Future<void> _reload() async { teams = await Native.call('team.list') as List; if (mounted) setState(() {}); }

  void _open(Map<String, dynamic> t) {
    setState(() {
      id = t['id']; name = t['name']; format = t['format']; sel = 0;
      members = (t['members'] as List).map((m) => PSet.fromJson(Map<String, dynamic>.from(m))).toList();
      score = null; types = null; matchups = []; issues = [];
    });
    _analyze();
  }

  List<Map<String, dynamic>> get _json => members.map((m) => m.toJson()).toList();

  Future<void> _analyze() async {
    final valid = members.where((m) => m.species.isNotEmpty).toList();
    if (valid.isEmpty) return;
    final j = valid.map((m) => m.toJson()).toList();
    issues = await Native.call('team.validate', {'format': format, 'members': j}) as List;
    score = Map<String, dynamic>.from(await Native.call('team.evaluate', {'format': format, 'members': j}));
    types = Map<String, dynamic>.from(await Native.call('team.types', {'members': j}));
    if (mounted) setState(() {});
  }

  Future<void> _save() async {
    final r = await AppScope.of(context).run('Salvando time', () async => await Native.call('team.save', {'id': id, 'name': name, 'format': format, 'members': _json}));
    if (r != null) { id = r['id']; await _reload(); }
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
      SizedBox(width: 260, child: Container(
        decoration: BoxDecoration(border: Border(right: BorderSide(color: context.sy.border))),
        child: Column(children: [
          Padding(padding: const EdgeInsets.all(SySpace.s12), child: Row(children: [
            Expanded(child: Text('Times salvos', style: Theme.of(context).textTheme.titleSmall)),
            IconButton(tooltip: 'Novo time', icon: const Icon(Icons.add, size: 18), onPressed: () => setState(() { id = null; name = 'Novo time'; members = [PSet()]; sel = 0; score = null; issues = []; })),
          ])),
          Expanded(child: teams.isEmpty ? const EmptyState('Nenhum time salvo.') : ListView(children: [
            for (final t in teams) ListTile(dense: true, selected: t['id'] == id, title: Text(t['name']), subtitle: Text('${t['format']} · v${t['version']} · ${(t['members'] as List).length} Pokémon'), onTap: () => _open(Map<String, dynamic>.from(t))),
          ])),
        ]),
      )),
      Expanded(child: members.isEmpty ? const EmptyState('Selecione ou crie um time.', icon: Icons.groups_outlined) : ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
        Row(children: [
          SizedBox(width: 260, child: TextFormField(key: ValueKey(id), initialValue: name, decoration: const InputDecoration(labelText: 'Nome do time'), onChanged: (v) => name = v)),
          const SizedBox(width: SySpace.s12),
          SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))],
              selected: {format}, onSelectionChanged: (v) { setState(() => format = v.first); _analyze(); }),
          const Spacer(),
          if (id != null) ...[
            OutlinedButton(onPressed: () => _versions(), child: const Text('Versões')),
            const SizedBox(width: SySpace.s8),
            OutlinedButton(onPressed: () async { await Native.call('team.duplicate', {'id': id, 'name': '$name (cópia)'}); _reload(); }, child: const Text('Duplicar')),
            const SizedBox(width: SySpace.s8),
            OutlinedButton(onPressed: _export, child: Text(tr('common.export'))),
            const SizedBox(width: SySpace.s8),
            OutlinedButton(onPressed: () async { await Native.call('team.delete', {'id': id}); setState(() { id = null; members = []; }); _reload(); }, child: Text(tr('common.delete'))),
            const SizedBox(width: SySpace.s8),
          ],
          FilledButton(onPressed: _save, child: Text(tr('common.save'))),
        ]),
        const SizedBox(height: SySpace.s12),
        Wrap(spacing: SySpace.s8, children: [
          for (var i = 0; i < members.length; i++)
            ChoiceChip(label: Text(members[i].species.isEmpty ? 'Vazio' : st.speciesName(members[i].species)), selected: sel == i, onSelected: (_) => setState(() => sel = i)),
          if (members.length < 6) ActionChip(label: const Text('+ Integrante'), onPressed: () => setState(() { members.add(PSet()); sel = members.length - 1; })),
        ]),
        const SizedBox(height: SySpace.s12),
        Panel(title: 'Editor de integrante', actions: [
          TextButton(onPressed: members[sel].species.isEmpty ? null : () => _replace(sel), child: const Text('Sugerir substitutos')),
          TextButton(onPressed: () => setState(() { members.removeAt(sel); sel = 0; if (members.isEmpty) members.add(PSet()); _analyze(); }), child: const Text('Remover')),
        ], child: SetEditor(key: ValueKey('$id-$sel-${members[sel].species}'), set: members[sel], onChanged: (s) { members[sel] = s; _analyze(); })),
        const SizedBox(height: SySpace.s12),
        if (issues.isNotEmpty) Panel(title: 'Legalidade', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [for (final i in issues) Text('• ${i['message']}', style: TextStyle(color: context.sy.dangerText))])),
        if (issues.isNotEmpty) const SizedBox(height: SySpace.s12),
        if (score != null) ScorePanel(score: score!),
        const SizedBox(height: SySpace.s12),
        if (types != null) _typeMatrix(st),
        const SizedBox(height: SySpace.s12),
        _matchupPanel(st),
      ])),
    ]);
  }

  Widget _typeMatrix(AppState st) {
    final rows = (types!['defensive'] as List);
    final shared = List<String>.from(types!['shared_weaknesses']);
    final uncovered = List<String>.from(types!['uncovered']);
    return Panel(title: 'Matriz de cobertura defensiva', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      SingleChildScrollView(scrollDirection: Axis.horizontal, child: DataTable(columnSpacing: 12, columns: [
        const DataColumn(label: Text('Ataque')),
        for (final m in members.where((m) => m.species.isNotEmpty)) DataColumn(label: Text(st.speciesName(m.species))),
        const DataColumn(label: Text('Fracos')), const DataColumn(label: Text('Resist.')),
      ], rows: [
        for (final r in rows) DataRow(cells: [
          DataCell(TypeBadge(r['attacking'])),
          for (final m in r['multipliers']) DataCell(Text(_mult(m), style: mono(context, color: m > 1 ? context.sy.dangerText : m < 1 ? context.sy.success : context.sy.textSecondary))),
          DataCell(Text('${r['weak']}', style: mono(context))), DataCell(Text('${r['resist'] + r['immune']}', style: mono(context))),
        ]),
      ])),
      const SizedBox(height: SySpace.s8),
      Text('Fraquezas compartilhadas: ${shared.isEmpty ? 'nenhuma' : shared.join(', ')}', style: Theme.of(context).textTheme.bodySmall),
      Text('Tipos sem cobertura superefetiva: ${uncovered.isEmpty ? 'nenhum' : uncovered.join(', ')}', style: Theme.of(context).textTheme.bodySmall),
    ]));
  }

  String _mult(dynamic m) => m == 0 ? '0' : m == 0.25 ? '¼' : m == 0.5 ? '½' : m == 1 ? '1' : m == 2 ? '2' : m == 4 ? '4' : '$m';

  Widget _matchupPanel(AppState st) => Panel(title: 'Matriz de matchups', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Expanded(child: TextField(decoration: const InputDecoration(labelText: 'Adversários (ids separados por vírgula, ex.: kingambit, pelipper)'), onChanged: (v) => matchupInput = v)),
          const SizedBox(width: SySpace.s8),
          OutlinedButton(onPressed: () async {
            final opps = matchupInput.split(',').map((e) => e.trim()).where((e) => e.isNotEmpty).toList();
            matchups = await Native.call('team.matchups', {'format': format, 'members': _json.where((m) => (m['species'] as String).isNotEmpty).toList(), 'opponents': opps}) as List;
            setState(() {});
          }, child: const Text('Calcular')),
        ]),
        if (matchups.isNotEmpty) DataTable(columns: const [DataColumn(label: Text('Membro')), DataColumn(label: Text('Adversário')), DataColumn(label: Text('Causa (máx)')), DataColumn(label: Text('Recebe (máx)')), DataColumn(label: Text('Mais rápido'))],
            rows: [for (final m in matchups) DataRow(cells: [
              DataCell(Text(st.speciesName(m['member']))), DataCell(Text(st.speciesName(m['opponent']))),
              DataCell(Text(pct(m['best_out_pct']), style: mono(context))), DataCell(Text(pct(m['best_in_pct']), style: mono(context, color: (m['best_in_pct'] as num) >= 100 ? context.sy.dangerText : null))),
              DataCell(Text(m['faster'] == null ? 'empate' : m['faster'] ? 'sim' : 'não')),
            ])]),
        Text('Adversários usam hipótese padrão (sem dados de meta): resultado indicativo.', style: Theme.of(context).textTheme.bodySmall),
      ]));

  Future<void> _replace(int index) async {
    final st = AppScope.of(context);
    var keepRole = true;
    Map<String, dynamic>? prop;
    Future<void> load(StateSetter set) async {
      prop = Map<String, dynamic>.from(await Native.call('team.replace', {'format': format, 'members': _json, 'index': index, 'locks': {'role': keepRole}}));
      set(() {});
    }
    await showDialog(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, set) {
      if (prop == null) load(set);
      return AlertDialog(
        title: Text('Substituir ${st.speciesName(members[index].species)}'),
        content: SizedBox(width: 640, height: 460, child: prop == null ? const Center(child: CircularProgressIndicator()) : Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text('Função original: ${(prop!['original_roles'] as List).join(', ')} · Nota atual ${prop!['before']['total']} (${prop!['before']['grade']})'),
          Row(children: [Checkbox(value: keepRole, onChanged: (v) { keepRole = v ?? true; prop = null; set(() {}); }), const Text('Manter função estratégica')]),
          Expanded(child: ListView(children: [
            for (final c in prop!['candidates']) ListTile(dense: true,
                title: Text('${st.speciesName(c['set']['species'])}  ·  ${c['score_after']['total']} (${c['delta'] >= 0 ? '+' : ''}${c['delta']})'),
                subtitle: Text('${(c['roles'] as List).join(', ')} · ${(c['set']['moves'] as List).join(', ')}${(c['issues'] as List).isNotEmpty ? ' · ${(c['issues'] as List).length} problema(s)' : ''}'),
                trailing: OutlinedButton(onPressed: () { setState(() => members[index] = PSet.fromJson(Map<String, dynamic>.from(c['set']))); Navigator.pop(ctx); _analyze(); }, child: const Text('Aplicar'))),
          ])),
          Text('Nenhuma alteração é aplicada sem sua confirmação. Salve para criar nova versão.', style: Theme.of(context).textTheme.bodySmall),
        ])),
        actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: const Text('Fechar'))],
      );
    }));
  }

  Future<void> _versions() async {
    final vs = await Native.call('team.versions', {'id': id}) as List;
    if (!mounted) return;
    await showDialog(context: context, builder: (ctx) => AlertDialog(
      title: const Text('Versões'),
      content: SizedBox(width: 480, height: 360, child: ListView(children: [
        for (final v in vs.reversed) ListTile(dense: true, title: Text('v${v['version']} · ${(v['members'] as List).length} Pokémon'), subtitle: Text(v['note'] ?? ''),
            trailing: TextButton(onPressed: () async { final r = await Native.call('team.restore', {'id': id, 'version': v['version']}); if (ctx.mounted) Navigator.pop(ctx); _open(Map<String, dynamic>.from(r)); _reload(); }, child: const Text('Restaurar'))),
      ])),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: const Text('Fechar'))],
    ));
  }

  Future<void> _export() async {
    final dir = Directory('${Platform.environment['USERPROFILE'] ?? Platform.environment['HOME'] ?? '.'}${Platform.pathSeparator}Documents');
    final f = File('${dir.existsSync() ? dir.path : '.'}${Platform.pathSeparator}sybero-team-${name.replaceAll(RegExp(r'[^A-Za-z0-9]'), '_')}.json');
    await f.writeAsString(const JsonEncoder.withIndent('  ').convert({'schema': 1, 'name': name, 'format': format, 'members': _json}));
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('Exportado: ${f.path}')));
  }
}

class ScorePanel extends StatelessWidget {
  final Map<String, dynamic> score;
  const ScorePanel({super.key, required this.score});
  @override
  Widget build(BuildContext context) => Panel(title: 'Avaliação do time', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Text('${score['total']}', style: mono(context, size: 32, weight: FontWeight.w600)),
          const SizedBox(width: SySpace.s8),
          Container(padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2), decoration: BoxDecoration(border: Border.all(color: context.sy.primary), borderRadius: BorderRadius.circular(SyRadius.xs)),
              child: Text(score['grade'], style: mono(context, size: SyType.subtitle, color: context.sy.primaryText))),
          const SizedBox(width: SySpace.s12),
          Text('Confiança ${(score['confidence'] * 100).toStringAsFixed(0)}%', style: Theme.of(context).textTheme.bodySmall),
        ]),
        const SizedBox(height: SySpace.s8),
        for (final d in score['dimensions']) Padding(padding: const EdgeInsets.symmetric(vertical: 3), child: Row(children: [
          SizedBox(width: 150, child: Text('${d['name']} (${((d['weight'] as num) * 100).round()}%)', style: Theme.of(context).textTheme.bodySmall)),
          SizedBox(width: 160, child: Meter((d['score'] as num) / 100, color: context.sy.primary)),
          SizedBox(width: 40, child: Text(' ${(d['score'] as num).round()}', style: mono(context))),
          Expanded(child: Text(d['rationale'], style: Theme.of(context).textTheme.bodySmall, overflow: TextOverflow.ellipsis)),
        ])),
        for (final l in score['limitations']) Text('Limitação: $l', style: Theme.of(context).textTheme.bodySmall),
      ]));
}

List<String> get allTypes => _types;
