// Visão geral, Simulador, Treinamento, Histórico e Configurações.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:convert';
import 'dart:io';
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../l10n/strings.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/choice_dialog.dart';
import '../widgets/common.dart';

String _docs() { final d = Directory('${Platform.environment['USERPROFILE'] ?? Platform.environment['HOME'] ?? '.'}${Platform.pathSeparator}Documents'); return d.existsSync() ? d.path : '.'; }

class OverviewScreen extends StatefulWidget {
  const OverviewScreen({super.key});
  @override
  State<OverviewScreen> createState() => _OverviewScreenState();
}

class _OverviewScreenState extends State<OverviewScreen> {
  int teams = 0, inv = 0;
  Map<String, dynamic>? stats;
  @override
  void initState() { super.initState(); _load(); }
  Future<void> _load() async {
    teams = (await Native.call('team.list') as List).length;
    inv = (await Native.call('inventory.list', {'filter': {'limit': 100000}}) as List).length;
    stats = Map<String, dynamic>.from(await Native.call('history.stats'));
    if (mounted) setState(() {});
  }
  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    final ds = st.info['dataset'] ?? {};
    Widget tile(String k, String v, int nav) => SizedBox(width: 220, child: InkWell(onTap: () => st.go(nav), child: Panel(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(k, style: Theme.of(context).textTheme.bodySmall), Text(v, style: mono(context, size: 24, weight: FontWeight.w600))]))));
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader(SyBrand.name, subtitle: SyBrand.slogan),
      if (ds['validation'] != 'verified') Banner2.warn(context, '${tr('data.unverified')} · ${ds['source'] ?? ''}'),
      const SizedBox(height: SySpace.s16),
      Wrap(spacing: SySpace.s12, runSpacing: SySpace.s12, children: [
        tile('Times salvos', '$teams', 3), tile('Pokémon no inventário', '$inv', 4), tile('Partidas registradas', '${stats?['total'] ?? 0}', 9),
        tile('Espécies no dataset', '${ds['counts']?['species'] ?? st.species.length}', 6),
      ]),
      const SizedBox(height: SySpace.s16),
      Panel(title: 'Dados', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        KV('Dataset', '${ds['dataset_id']}'), KV('Fonte', '${ds['source']}'), KV('Licença', '${ds['source_license']}'), KV('Gerado em', '${ds['generated_at']}'),
        KV('Regulamento', '${ds['regulation']}'), KV('Validação', '${ds['validation']}'), KV('SHA-256', '${st.info['dataset_sha256']}'.substring(0, 16)),
        KV('Motor', 'v${st.info['engine_version']} · schema ${st.info['schema']} · perfil ${st.profile}'),
      ])),
      const SizedBox(height: SySpace.s16),
      Panel(title: 'Ações rápidas', child: Wrap(spacing: SySpace.s8, children: [
        FilledButton(onPressed: () => st.go(1), child: const Text('Nova partida')),
        OutlinedButton(onPressed: () => st.go(2), child: const Text('Construir time')),
        OutlinedButton(onPressed: () => st.go(6), child: const Text('Calculadora de dano')),
      ])),
    ]);
  }
}

class SimulatorScreen extends StatefulWidget {
  const SimulatorScreen({super.key});
  @override
  State<SimulatorScreen> createState() => _SimulatorScreenState();
}

class _SimulatorScreenState extends State<SimulatorScreen> {
  List<dynamic> teams = [];
  String? a, b;
  String format = 'doubles';
  bool aiA = true;
  int runs = 1;
  Map<String, dynamic>? last;
  int winsA = 0, done = 0;
  @override
  void initState() { super.initState(); Native.call('team.list').then((t) => setState(() => teams = t as List)); }

  Future<void> _run() async {
    final ta = teams.firstWhere((t) => t['id'] == a)['members'];
    final tb = teams.firstWhere((t) => t['id'] == b)['members'];
    winsA = 0; done = 0;
    for (var i = 0; i < runs; i++) {
      final r = await AppScope.of(context).run('Simulando ${i + 1}/$runs', () async => await Native.call('sim.battle', {'format': format, 'team_a': ta, 'team_b': tb, 'seed': i + 1, 'ai_side_a': aiA}));
      if (r == null || !mounted) return;
      last = Map<String, dynamic>.from(r); done++;
      if (last!['winner'] == 0) winsA++;
      setState(() {});
    }
  }

  @override
  Widget build(BuildContext context) => ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
        const PageHeader('Simulador', subtitle: 'Simulação completa entre dois times salvos. Resultados simulados não são taxas de vitória observadas.'),
        Panel(title: 'Configuração', child: Wrap(spacing: SySpace.s12, runSpacing: SySpace.s12, crossAxisAlignment: WrapCrossAlignment.center, children: [
          SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))], selected: {format}, onSelectionChanged: (v) => setState(() => format = v.first)),
          for (final side in ['A', 'B']) SizedBox(width: 220, child: DropdownButtonFormField<String>(initialValue: side == 'A' ? a : b, decoration: InputDecoration(labelText: 'Time $side'),
              items: teams.map((t) => DropdownMenuItem(value: t['id'] as String, child: Text(t['name']))).toList(), onChanged: (v) => setState(() => side == 'A' ? a = v : b = v))),
          FilterChip(label: const Text('Time A usa motor estratégico'), selected: aiA, onSelected: (v) => setState(() => aiA = v)),
          SizedBox(width: 100, child: TextFormField(initialValue: '$runs', decoration: const InputDecoration(labelText: 'Execuções'), onChanged: (v) => runs = (int.tryParse(v) ?? 1).clamp(1, 50))),
          FilledButton(onPressed: a == null || b == null ? null : _run, child: const Text('Simular')),
        ])),
        const SizedBox(height: SySpace.s12),
        if (teams.length < 2) const Panel(child: EmptyState('Salve ao menos dois times para simular.')),
        if (last != null) Panel(title: 'Resultado · A venceu $winsA de $done (simulado)', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          KV('Turnos', '${last!['turns']}'), KV('Vencedor (última)', last!['winner'] == null ? 'indefinido' : last!['winner'] == 0 ? 'Time A' : 'Time B'),
          const SizedBox(height: SySpace.s8),
          SizedBox(height: 300, child: ListView(children: [for (final e in last!['log']) Text(jsonEncode(e), style: mono(context, size: 11))])),
        ])),
      ]);
}

class TrainingScreen extends StatefulWidget {
  const TrainingScreen({super.key});
  @override
  State<TrainingScreen> createState() => _TrainingScreenState();
}

class _TrainingScreenState extends State<TrainingScreen> {
  List<dynamic> hist = [];
  String? sessionId;
  Map<String, dynamic>? review, personal, grade;
  List<dynamic> turns = [];
  int? turnSel;
  String? error;

  @override
  void initState() { super.initState(); _load(); }
  Future<void> _load() async {
    hist = await Native.call('history.list') as List;
    personal = Map<String, dynamic>.from(await Native.call('history.personal'));
    if (mounted) setState(() {});
  }

  Future<void> _open(String id) async {
    sessionId = id; review = null; grade = null; turnSel = null; error = null;
    turns = await Native.call('replay.turns', {'session_id': id}) as List;
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader('Treinamento', subtitle: 'Revisão turno a turno com a informação disponível em cada decisão, cenários de treino e evolução pessoal.'),
      if (error != null) ...[Banner2.error(context, error!), const SizedBox(height: SySpace.s8)],
      if (personal != null) _personal(st),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Partidas', child: hist.isEmpty ? const EmptyState('Finalize partidas em Batalhas (registrando os turnos) para revisá-las aqui.') : Column(children: [
        for (final h in hist) if (h['session_id'] != null) ListTile(dense: true, selected: h['session_id'] == sessionId,
            title: Text('${h['result'] == 'win' ? 'Vitória' : 'Derrota'} · ${h['format']} · vs ${(h['opponents'] as List).map((x) => st.speciesName(x)).join(', ')}'),
            subtitle: Text(DateTime.fromMillisecondsSinceEpoch(h['created_ms']).toString().substring(0, 16)), onTap: () => _open(h['session_id'])),
      ])),
      const SizedBox(height: SySpace.s12),
      if (sessionId != null) Panel(title: 'Revisão da partida (${turns.length} turno(s) registrado(s))', actions: [
        FilledButton(onPressed: turns.isEmpty ? null : () async {
          final r = await st.run('Revisando partida', () async => await Native.call('replay.review', {'session_id': sessionId, 'profile': st.profile}));
          if (r != null) { setState(() => review = Map<String, dynamic>.from(r)); _load(); }
        }, child: const Text('Revisar decisões')),
      ], child: turns.isEmpty ? const EmptyState('Esta partida não tem turnos registrados com ações estruturadas.') : review == null ? Text('Clique em "Revisar decisões". Cada turno é avaliado apenas com o que se sabia naquele momento.', style: Theme.of(context).textTheme.bodySmall) : _review()),
      const SizedBox(height: SySpace.s12),
      if (turns.isNotEmpty) _scenario(st),
    ]);
  }

  Widget _personal(AppState st) {
    final p = personal!;
    final mons = Map<String, dynamic>.from(p['by_my_pokemon']);
    return Panel(title: 'Evolução competitiva · ${p['total']['wins']}/${p['total']['games']} vitórias', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      for (final i in p['insights']) Text('• $i'),
      const SizedBox(height: SySpace.s8),
      if (mons.isNotEmpty) Wrap(spacing: SySpace.s16, runSpacing: SySpace.s4, children: [for (final e in mons.entries) Text('${e.key}: ${e.value['wins']}/${e.value['games']}', style: mono(context))]),
      Text(p['note'], style: Theme.of(context).textTheme.bodySmall),
    ]));
  }

  Widget _review() {
    final r = review!;
    final leads = r['leads'];
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Wrap(spacing: SySpace.s16, children: [
        KV('Decisões críticas', '${(r['critical_turns'] as List).length} (turnos ${(r['critical_turns'] as List).join(', ')})'),
        KV('Arrependimento médio', r['avg_regret'] == null ? '—' : (r['avg_regret'] as num).toStringAsFixed(3)),
        KV('Trocas', '${r['switch_decisions']} · arrependimento ${r['switch_avg_regret'] == null ? '—' : (r['switch_avg_regret'] as num).toStringAsFixed(3)}'),
      ]),
      if (leads != null) Text('Leads: escolhidos ${(leads['chosen'] as List).join(' + ')} (${leads['chosen_score']}) · sugeridos ${(leads['suggested'] as List).join(' + ')} (${leads['suggested_score']}) — ${leads['basis']}', style: Theme.of(context).textTheme.bodySmall),
      const SizedBox(height: SySpace.s8),
      DataTable(columnSpacing: 14, columns: const [DataColumn(label: Text('Turno')), DataColumn(label: Text('Tipo')), DataColumn(label: Text('Realizada')), DataColumn(label: Text('Posição')),
        DataColumn(label: Text('Arrependimento')), DataColumn(label: Text('Melhor estimada'))], rows: [
        for (final t in r['turns']) DataRow(cells: [
          DataCell(Text('${t['turn']}', style: mono(context))), DataCell(Text(t['kind'])),
          DataCell(SizedBox(width: 260, child: Text(t['chosen'] ?? (t['notes'] as List).join('; '), overflow: TextOverflow.ellipsis))),
          DataCell(Text(t['rank'] == null ? '—' : '${t['rank']}/${t['candidates']}', style: mono(context))),
          DataCell(SizedBox(width: 130, child: Row(children: [Expanded(child: Meter(((t['regret'] ?? 0) as num).toDouble() * 5, color: t['critical'] == true ? context.sy.danger : context.sy.primary)),
            Text(' ${t['regret'] == null ? '—' : (t['regret'] as num).toStringAsFixed(3)}', style: mono(context, color: t['critical'] == true ? context.sy.dangerText : null))]))),
          DataCell(SizedBox(width: 260, child: Text(t['best'], overflow: TextOverflow.ellipsis))),
        ]),
      ]),
      const SizedBox(height: SySpace.s8),
      Text('Condições de vitória (último estado registrado):', style: Theme.of(context).textTheme.titleSmall),
      for (final w in r['win_conditions']) Text('• $w', style: Theme.of(context).textTheme.bodySmall),
      Text(r['disclaimer'], style: Theme.of(context).textTheme.bodySmall),
    ]);
  }

  Widget _scenario(AppState st) {
    final t = turnSel == null ? null : turns.firstWhere((x) => x['turn'] == turnSel, orElse: () => null);
    return Panel(title: 'Cenário de treino', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Wrap(spacing: SySpace.s8, children: [for (final x in turns) ChoiceChip(label: Text('Turno ${x['turn']}'), selected: turnSel == x['turn'], onSelected: (_) => setState(() { turnSel = x['turn']; grade = null; }))]),
      if (t != null) ...[
        const SizedBox(height: SySpace.s8),
        Text('Situação (somente o que era conhecido):', style: Theme.of(context).textTheme.titleSmall),
        for (final o in t['situation']['opponent']) Text('Adversário: ${st.speciesName(o['species'])} ${(o['hp_pct'] as num).round()}%${o['active_slot'] != null ? ' (ativo)' : ''}${(o['revealed_moves'] as List).isEmpty ? '' : ' · ${(o['revealed_moves'] as List).map((m) => st.moveName(m)).join(', ')}'}', style: mono(context)),
        for (final m in t['situation']['mine']) if (m['brought'] == true) Text('Seu: ${st.speciesName(t['situation']['team']['sets'][m['index']]['species'])} ${(m['hp_pct'] as num).round()}%${m['active_slot'] != null ? ' (ativo)' : ''}', style: mono(context)),
        const SizedBox(height: SySpace.s8),
        FilledButton(onPressed: () async {
          final r = await pickChoices(context, Map<String, dynamic>.from(t['situation']), askOpponent: false, title: 'Qual seria sua jogada?');
          if (r == null) return;
          try { grade = Map<String, dynamic>.from(await Native.call('training.grade', {'session_id': sessionId, 'turn': turnSel, 'choices': r['choices']})); setState(() {}); }
          catch (e) { setState(() => error = e.toString()); }
        }, child: const Text('Escolher jogada e avaliar')),
        if (grade != null) Padding(padding: const EdgeInsets.only(top: SySpace.s8), child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(grade!['rank'] == null ? 'Jogada não avaliada: ${(grade!['notes'] as List).join('; ')}' : 'Sua jogada ficou em ${grade!['rank']}º de ${grade!['candidates']} (arrependimento ${(grade!['regret'] as num).toStringAsFixed(3)})',
              style: TextStyle(color: grade!['critical'] == true ? context.sy.dangerText : context.sy.success)),
          Text('Na partida você fez: ${(t['recorded']['my_actions'] as List).join('; ')}', style: Theme.of(context).textTheme.bodySmall),
          for (final a in grade!['alternatives']) Text('• ${a[0]} (${a[1]})', style: Theme.of(context).textTheme.bodySmall),
        ])),
      ],
    ]));
  }
}

class HistoryScreen extends StatefulWidget {
  const HistoryScreen({super.key});
  @override
  State<HistoryScreen> createState() => _HistoryScreenState();
}

class _HistoryScreenState extends State<HistoryScreen> {
  List<dynamic> hist = [];
  Map<String, dynamic>? stats;
  @override
  void initState() { super.initState(); _load(); }
  Future<void> _load() async { hist = await Native.call('history.list') as List; stats = Map<String, dynamic>.from(await Native.call('history.stats')); if (mounted) setState(() {}); }
  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    final byf = Map<String, dynamic>.from(stats?['by_format'] ?? {});
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader('Histórico', subtitle: 'Taxas observadas no seu histórico local.'),
      Wrap(spacing: SySpace.s12, children: [for (final e in byf.entries) SizedBox(width: 220, child: Panel(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(e.key, style: Theme.of(context).textTheme.bodySmall), Text('${e.value[0]}/${e.value[1]} vitórias', style: mono(context, size: 18)),
        Meter(e.value[1] == 0 ? 0 : e.value[0] / e.value[1], color: context.sy.primary)])))]),
      if ((stats?['hardest_opponents'] as List? ?? []).isNotEmpty) ...[const SizedBox(height: SySpace.s12), Panel(title: 'Principais dificuldades (≥3 partidas)', child: Column(children: [
        for (final h in stats!['hardest_opponents']) KV(st.speciesName(h[0]), '${h[1]}/${h[2]} vitórias')]))],
      const SizedBox(height: SySpace.s12),
      Panel(padding: EdgeInsets.zero, child: hist.isEmpty ? EmptyState(tr('common.empty')) : DataTable(columns: const [DataColumn(label: Text('Data')), DataColumn(label: Text('Formato')), DataColumn(label: Text('Resultado')), DataColumn(label: Text('Adversários'))], rows: [
        for (final h in hist) DataRow(cells: [DataCell(Text(DateTime.fromMillisecondsSinceEpoch(h['created_ms']).toString().substring(0, 16), style: mono(context))), DataCell(Text(h['format'])),
          DataCell(Text(h['result'] == 'win' ? 'Vitória' : 'Derrota', style: TextStyle(color: h['result'] == 'win' ? context.sy.success : context.sy.dangerText))),
          DataCell(Text((h['opponents'] as List).map((x) => st.speciesName(x)).join(', ')))]),
      ])),
    ]);
  }
}

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key});
  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    final backupPath = '${_docs()}${Platform.pathSeparator}sybero-backup.json';
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader('Configurações'),
      Panel(title: 'Aparência e idioma', child: Wrap(spacing: SySpace.s12, runSpacing: SySpace.s12, children: [
        SegmentedButton<ThemeMode>(segments: const [ButtonSegment(value: ThemeMode.system, label: Text('Sistema')), ButtonSegment(value: ThemeMode.dark, label: Text('Escuro')), ButtonSegment(value: ThemeMode.light, label: Text('Claro'))],
            selected: {st.themeMode}, onSelectionChanged: (v) => st.setTheme(v.first)),
        SegmentedButton<String>(segments: const [ButtonSegment(value: 'pt', label: Text('Português (BR)')), ButtonSegment(value: 'en', label: Text('English'))], selected: {S.lang}, onSelectionChanged: (v) => st.setLang(v.first)),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Desempenho', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        SegmentedButton<String>(segments: const [ButtonSegment(value: 'ultra_lite', label: Text('Ultra Lite')), ButtonSegment(value: 'balanced', label: Text('Balanced')), ButtonSegment(value: 'performance', label: Text('Performance'))],
            selected: {st.profile}, onSelectionChanged: (v) => st.setProfile(v.first)),
        const SizedBox(height: SySpace.s8),
        Text('Perfis alteram profundidade, threads e tempo de busca; nunca as fórmulas ou regras. Processadores: ${Platform.numberOfProcessors}.', style: Theme.of(context).textTheme.bodySmall),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Conformidade', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(tr('compliance.live')),
        Row(children: [Checkbox(value: st.liveAssistAuthorized, onChanged: (v) async {
          if (v == true) {
            final ok = await showDialog<bool>(context: context, builder: (c) => AlertDialog(title: const Text('Confirmar ambiente autorizado'),
              content: const Text('Confirmo que utilizarei a assistência durante partidas apenas em ambientes onde ela é expressamente permitida (ex.: partidas casuais/treino). O aplicativo não lê memória, não intercepta rede e não automatiza comandos.'),
              actions: [TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Cancelar')), FilledButton(onPressed: () => Navigator.pop(c, true), child: const Text('Confirmo'))]));
            if (ok == true) st.setLiveAssist(true);
          } else { st.setLiveAssist(false); }
        }), const Text('Habilitar modo de assistência ao vivo (desabilitado por padrão)')]),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Dados e backup', child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
        OutlinedButton(onPressed: () async {
          final r = await st.run('Exportando backup', () async => await Native.call('backup.export'));
          if (r != null) { await File(backupPath).writeAsString(const JsonEncoder.withIndent('  ').convert(r)); if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('Backup salvo em $backupPath'))); }
        }, child: const Text('Exportar backup completo')),
        OutlinedButton(onPressed: () async {
          await st.run('Importando backup', () async => Native.call('backup.import', {'backup': jsonDecode(await File(backupPath).readAsString())}));
        }, child: Text('Importar de $backupPath')),
        OutlinedButton(onPressed: () => st.run('Restaurando dataset embutido', () async { await Native.call('data.reset'); await st.load(); }), child: const Text('Restaurar dataset embutido')),
        OutlinedButton(onPressed: () async {
          final ok = await showDialog<bool>(context: context, builder: (c) => AlertDialog(title: const Text('Excluir histórico e sessões?'), content: const Text('Esta ação não pode ser desfeita.'),
              actions: [TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('Cancelar')), FilledButton(onPressed: () => Navigator.pop(c, true), child: const Text('Excluir'))]));
          if (ok == true) await st.run('Excluindo', () async => Native.call('history.delete_all'));
        }, child: const Text('Excluir histórico e sessões')),
      ])),
      if (st.error != null) ...[const SizedBox(height: SySpace.s8), Banner2.error(context, st.error!)],
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Sobre', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        const KV('Produto', SyBrand.desktopEdition), const KV('Versão', SyBrand.version), const KV('Autor', SyBrand.author),
        Text('Dados de referência: Pokémon Showdown (MIT). Fontes Inter e JetBrains Mono (OFL). Pokémon é marca de seus respectivos titulares; este software não é afiliado.', style: Theme.of(context).textTheme.bodySmall),
      ])),
    ]);
  }
}
