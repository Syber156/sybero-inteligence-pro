// Tela de batalha: sessão isolada, observações, campo e recomendações progressivas.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:async';
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/choice_dialog.dart';
import '../widgets/common.dart';

const _weathers = {'': 'Nenhum', 'Sun': 'Sol', 'Rain': 'Chuva', 'Sand': 'Areia', 'Snow': 'Neve'};
const _terrains = {'': 'Nenhum', 'Electric': 'Elétrico', 'Grassy': 'Grama', 'Psychic': 'Psíquico', 'Misty': 'Névoa'};
const _statuses = {'': '—', 'brn': 'BRN', 'par': 'PAR', 'psn': 'PSN', 'tox': 'TOX', 'slp': 'SLP', 'frz': 'FRZ'};

class BattleScreen extends StatefulWidget {
  const BattleScreen({super.key});
  @override
  State<BattleScreen> createState() => _BattleScreenState();
}

class _BattleScreenState extends State<BattleScreen> {
  Map<String, dynamic>? session;
  List<dynamic> teams = [];
  String? teamId;
  String format = 'doubles';
  Map<String, dynamic>? rec;
  bool analyzing = false;
  Timer? _poll;
  String? error;
  bool liveMode = false;

  @override
  void initState() { super.initState(); _load(); }
  @override
  void dispose() { _poll?.cancel(); super.dispose(); }

  Future<void> _load() async {
    teams = await Native.call('team.list') as List<dynamic>;
    session = await Native.call('session.get') as Map<String, dynamic>?;
    if (session != null && session!['status'] == 'Finished') session = null;
    if (mounted) setState(() {});
  }

  Future<void> _start() async {
    if (teamId == null) { setState(() => error = 'Selecione um time salvo.'); return; }
    Native.cancel();
    final s = await AppScope.of(context).run('Iniciando partida', () async => await Native.call('session.start', {'format': format, 'team_id': teamId}));
    if (s != null) setState(() { session = Map<String, dynamic>.from(s); rec = null; error = null; });
  }

  Future<void> _update(Map<String, dynamic> patch) async {
    try {
      final s = await Native.call('session.update', patch);
      setState(() { session = Map<String, dynamic>.from(s); rec = null; });
    } catch (e) { setState(() => error = e.toString()); }
  }

  Future<void> _analyze() async {
    final st = AppScope.of(context);
    setState(() { analyzing = true; error = null; rec = null; });
    _poll = Timer.periodic(const Duration(milliseconds: 400), (_) async {
      final p = Native.callSync('session.progress');
      if (p != null && mounted && analyzing) setState(() => rec = Map<String, dynamic>.from(p));
    });
    try {
      final r = await Native.call('session.recommend', {'profile': st.profile});
      if (mounted) setState(() => rec = Map<String, dynamic>.from(r));
    } catch (e) {
      if (mounted) setState(() => error = e.toString());
    } finally {
      _poll?.cancel();
      if (mounted) setState(() => analyzing = false);
    }
  }

  Future<void> _finish(String result) async {
    await Native.call('session.finish', {'result': result});
    setState(() { session = null; rec = null; });
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      PageHeader('Batalhas', subtitle: session == null ? 'Inicie uma partida com um time salvo' : 'Sessão ${session!['id']} · ${session!['format']} · turno ${session!['turn']}', actions: [
        if (session != null) ...[
          OutlinedButton(onPressed: () => _finish('win'), child: const Text('Vitória')),
          OutlinedButton(onPressed: () => _finish('loss'), child: const Text('Derrota')),
          OutlinedButton(onPressed: () => setState(() => session = null), child: const Text('Nova partida')),
        ],
      ]),
      Banner2.warn(context, '${st.info['dataset']?['validation'] == 'verified' ? '' : '${tr('data.unverified')}. '}${tr('compliance.live')}'),
      const SizedBox(height: SySpace.s12),
      if (error != null) ...[Banner2.error(context, error!), const SizedBox(height: SySpace.s12)],
      if (session == null) _startPanel(st) else _battleBody(st),
    ]);
  }

  Widget _startPanel(AppState st) => Panel(title: 'Nova partida', child: teams.isEmpty
      ? EmptyState('Nenhum time salvo. Crie um em "Meus times" ou no Team Builder.', action: OutlinedButton(onPressed: () => st.go(3), child: const Text('Abrir Meus times')))
      : Wrap(spacing: SySpace.s12, runSpacing: SySpace.s12, crossAxisAlignment: WrapCrossAlignment.center, children: [
          SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))],
              selected: {format}, onSelectionChanged: (v) => setState(() => format = v.first)),
          SizedBox(width: 260, child: DropdownButtonFormField<String>(initialValue: teamId, decoration: const InputDecoration(labelText: 'Time'),
              items: teams.map((t) => DropdownMenuItem(value: t['id'] as String, child: Text('${t['name']} (v${t['version']})'))).toList(), onChanged: (v) => setState(() => teamId = v))),
          Row(mainAxisSize: MainAxisSize.min, children: [
            Checkbox(value: liveMode, onChanged: st.liveAssistAuthorized ? (v) => setState(() => liveMode = v ?? false) : null),
            Text(st.liveAssistAuthorized ? 'Partida ao vivo (ambiente autorizado)' : 'Modo ao vivo desabilitado (Configurações)', style: Theme.of(context).textTheme.bodySmall),
          ]),
          FilledButton(onPressed: _start, child: const Text('Iniciar')),
        ]));

  Widget _battleBody(AppState st) {
    final s = session!;
    final sets = (s['team']['sets'] as List).cast<Map<String, dynamic>>();
    final mine = (s['mine'] as List).cast<Map<String, dynamic>>();
    final opp = (s['opponent'] as List).cast<Map<String, dynamic>>();
    final preview = List<String>.from(s['opponent_preview']);
    final slots = s['format'] == 'doubles' ? 2 : 1;
    return LayoutBuilder(builder: (ctx, c) {
      final wide = c.maxWidth > 1100;
      final left = Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        _oppPanel(st, opp, preview, slots),
        const SizedBox(height: SySpace.s12),
        _minePanel(st, sets, mine, slots),
        const SizedBox(height: SySpace.s12),
        _fieldPanel(Map<String, dynamic>.from(s['field'])),
        const SizedBox(height: SySpace.s12),
        _historyPanel(s),
      ]);
      final right = _recPanel(st);
      return wide
          ? Row(crossAxisAlignment: CrossAxisAlignment.start, children: [Expanded(flex: 3, child: left), const SizedBox(width: SySpace.s12), Expanded(flex: 2, child: right)])
          : Column(children: [left, const SizedBox(height: SySpace.s12), right]);
    });
  }

  Widget _oppPanel(AppState st, List<Map<String, dynamic>> opp, List<String> preview, int slots) {
    return Panel(title: 'Campo adversário', actions: [
      TextButton(onPressed: () => _editPreview(st, preview), child: Text('Team preview (${preview.length})')),
      TextButton(onPressed: () { final o = [...opp, {'species': '', 'hp_pct': 100.0, 'revealed_moves': [], 'active_slot': null}]; _editOpp(st, o, o.length - 1); }, child: const Text('Adicionar revelado')),
    ], child: opp.isEmpty
        ? const EmptyState('Informe os Pokémon adversários revelados. Nada é presumido como confirmado.')
        : Column(children: [for (var i = 0; i < opp.length; i++) _monRow(st, opp[i]['species'], (opp[i]['hp_pct'] as num).toDouble(), opp[i]['status'], opp[i]['active_slot'],
            sub: [
              if ((opp[i]['revealed_moves'] as List).isNotEmpty) 'Golpes: ${(opp[i]['revealed_moves'] as List).map((m) => st.moveName(m)).join(', ')}',
              if (opp[i]['item'] != null) 'Item: ${st.itemNames[opp[i]['item']] ?? opp[i]['item']}',
              if (opp[i]['ability'] != null) 'Habilidade: ${st.abilityNames[opp[i]['ability']] ?? opp[i]['ability']}',
            ].join(' · '), onTap: () => _editOpp(st, opp, i))]));
  }

  Widget _minePanel(AppState st, List<Map<String, dynamic>> sets, List<Map<String, dynamic>> mine, int slots) => Panel(
      title: 'Campo próprio e reservas',
      child: Column(children: [
        for (final m in mine)
          _monRow(st, sets[m['index']]['species'], (m['hp_pct'] as num).toDouble(), m['status'], m['active_slot'], dim: m['brought'] != true,
              sub: (sets[m['index']]['moves'] as List).map((x) => st.moveName(x)).join(', '), onTap: () => _editMine(st, mine, mine.indexOf(m), slots)),
      ]));

  Widget _monRow(AppState st, String species, double hp, String? status, dynamic slot, {String sub = '', VoidCallback? onTap, bool dim = false}) {
    final sp = st.speciesById(species);
    return InkWell(
      onTap: onTap,
      child: Opacity(opacity: dim ? 0.5 : 1, child: Padding(padding: const EdgeInsets.symmetric(vertical: SySpace.s4), child: Row(children: [
        SizedBox(width: 56, child: Text(slot == null ? 'Reserva' : 'Ativo ${slot + 1}', style: Theme.of(context).textTheme.bodySmall)),
        SizedBox(width: 150, child: Text(sp?.name ?? (species.isEmpty ? '?' : species), overflow: TextOverflow.ellipsis)),
        SizedBox(width: 130, child: Row(children: [for (final t in sp?.types ?? <String>[]) TypeBadge(t)])),
        SizedBox(width: 120, child: Meter(hp / 100)),
        SizedBox(width: 48, child: Text(' ${hp.toStringAsFixed(0)}%', style: mono(context))),
        SizedBox(width: 40, child: Text(status == null ? '' : status.toUpperCase(), style: mono(context, color: context.sy.warning))),
        Expanded(child: Text(sub, style: Theme.of(context).textTheme.bodySmall, overflow: TextOverflow.ellipsis)),
        Icon(Icons.edit_outlined, size: 14, color: context.sy.textSecondary),
      ]))),
    );
  }

  Widget _fieldPanel(Map<String, dynamic> f) {
    Widget toggle(String k, String label) => FilterChip(label: Text(label), selected: f[k] == true, onSelected: (v) { f[k] = v; _update({'field': f}); });
    return Panel(title: 'Campo', child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
      SizedBox(width: 140, child: DropdownButtonFormField<String>(initialValue: f['weather'] ?? '', decoration: const InputDecoration(labelText: 'Clima'),
          items: _weathers.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) { f['weather'] = (v ?? '').isEmpty ? null : v; _update({'field': f}); })),
      SizedBox(width: 140, child: DropdownButtonFormField<String>(initialValue: f['terrain'] ?? '', decoration: const InputDecoration(labelText: 'Terreno'),
          items: _terrains.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) { f['terrain'] = (v ?? '').isEmpty ? null : v; _update({'field': f}); })),
      toggle('trick_room', 'Trick Room'), toggle('my_tailwind', 'Tailwind (meu)'), toggle('opp_tailwind', 'Tailwind (adv.)'),
      toggle('my_reflect', 'Reflect (meu)'), toggle('my_light_screen', 'Light Screen (meu)'), toggle('opp_reflect', 'Reflect (adv.)'), toggle('opp_light_screen', 'Light Screen (adv.)'),
    ]));
  }

  Widget _historyPanel(Map<String, dynamic> s) {
    final st = AppScope.of(context);
    final hist = (s['history'] as List).cast<Map<String, dynamic>>();
    return Panel(title: 'Histórico de turnos', actions: [
      FilledButton(onPressed: () async {
        // Registra as escolhas estruturadas ANTES de atualizar HP/campo: o motor guarda as observações do momento da decisão.
        final r = await pickChoices(context, s);
        if (r == null) return;
        _update({'turn_record': {'turn': (s['turn'] as int) + 1, 'at_ms': 0, 'my_actions': [choicesLabel(st, s, r['choices'])],
          'opp_actions': [if ((r['opp'] as String).isNotEmpty) r['opp']], 'notes': [], 'my_choices': r['choices']}});
      }, child: const Text('Registrar turno')),
    ], child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (hist.isEmpty) Text('Registre suas ações a cada turno (antes de atualizar o HP) para permitir a revisão no Treinamento.', style: Theme.of(context).textTheme.bodySmall),
      for (final h in hist.reversed.take(8)) Text('T${h['turn']}: ${(h['my_actions'] as List).join('; ')}${(h['opp_actions'] as List).isEmpty ? '' : ' | adv.: ${(h['opp_actions'] as List).join('; ')}'}', style: mono(context)),
    ]));
  }

  Widget _recPanel(AppState st) {
    final r = rec;
    return Panel(title: 'Recomendação', actions: [
      if (analyzing) TextButton(onPressed: () { Native.cancel(); }, child: const Text('Cancelar')),
      FilledButton(onPressed: analyzing ? null : _analyze, child: Text(tr('battle.recommend'))),
    ], child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      if (analyzing) const LinearProgressIndicator(minHeight: 2),
      if (r == null && !analyzing) const EmptyState('Atualize o campo e clique em Analisar. O resultado inicial aparece rapidamente e é refinado progressivamente.', icon: Icons.analytics_outlined),
      if (r != null) ...[
        _evalBlock(tr('battle.best'), r['best'], highlight: true),
        if (r['second'] != null) _evalBlock(tr('battle.second'), r['second']),
        if (r['conservative'] != null) _evalBlock(tr('battle.conservative'), r['conservative']),
        const SizedBox(height: SySpace.s8),
        Text(tr('battle.risks'), style: Theme.of(context).textTheme.titleSmall),
        if ((r['risks'] as List).isEmpty) Text('Nenhum risco de KO ≥ 25% identificado.', style: Theme.of(context).textTheme.bodySmall),
        for (final x in r['risks']) Text('• $x', style: TextStyle(color: context.sy.dangerText, fontSize: SyType.secondary)),
        const SizedBox(height: SySpace.s8),
        Text(tr('battle.responses'), style: Theme.of(context).textTheme.titleSmall),
        for (final x in r['opponent_responses']) Text('• ${x['label']} (peso ${(x['weight'] * 100).toStringAsFixed(0)}%)', style: Theme.of(context).textTheme.bodySmall),
        const SizedBox(height: SySpace.s8),
        Text(tr('battle.confidence'), style: Theme.of(context).textTheme.titleSmall),
        _conf('Dados', r['confidence']['data']), _conf('Info. adversária', r['confidence']['hidden_info']), _conf('Busca', r['confidence']['search']), _conf('Geral', r['confidence']['overall']),
        for (final u in r['confidence']['unknowns']) Text('Desconhecido: $u', style: Theme.of(context).textTheme.bodySmall),
        const SizedBox(height: SySpace.s8),
        Text('${r['simulations']} simulações · ${r['rounds']} rodadas · ${r['elapsed_ms']} ms · ${r['complete'] == true ? 'concluído' : 'refinando…'}', style: mono(context, color: context.sy.textSecondary)),
        Text(r['disclaimer'] ?? tr('battle.disclaimer'), style: Theme.of(context).textTheme.bodySmall),
      ],
    ]));
  }

  Widget _conf(String k, dynamic v) => Padding(padding: const EdgeInsets.symmetric(vertical: 2), child: Row(children: [
        SizedBox(width: 120, child: Text(k, style: Theme.of(context).textTheme.bodySmall)),
        Expanded(child: Meter((v as num).toDouble())),
        SizedBox(width: 44, child: Text(' ${(v * 100).toStringAsFixed(0)}%', style: mono(context))),
      ]));

  Widget _evalBlock(String title, Map<String, dynamic> e, {bool highlight = false}) => Container(
        margin: const EdgeInsets.only(bottom: SySpace.s8),
        padding: const EdgeInsets.all(SySpace.s8),
        decoration: BoxDecoration(border: Border.all(color: highlight ? context.sy.primary : context.sy.border), borderRadius: BorderRadius.circular(SyRadius.sm)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(title, style: Theme.of(context).textTheme.bodySmall),
          Text(e['label'], style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: SySpace.s4),
          for (final j in e['justification']) Text('· $j', style: Theme.of(context).textTheme.bodySmall),
          Text('Heurística: esperado ${(e['heuristic_expected'] as num).toStringAsFixed(2)} · pior caso ${(e['heuristic_worst'] as num).toStringAsFixed(2)} (não é probabilidade de vitória)',
              style: mono(context, color: context.sy.textSecondary, size: 11)),
        ]),
      );

  // ---- Diálogos de edição ----
  Future<void> _editPreview(AppState st, List<String> preview) async {
    final list = [...preview];
    await showDialog(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, set) => AlertDialog(
      title: const Text('Team preview adversário'),
      content: SizedBox(width: 420, child: Column(mainAxisSize: MainAxisSize.min, children: [
        for (var i = 0; i < 6; i++)
          Padding(padding: const EdgeInsets.only(bottom: SySpace.s8), child: PickField(label: 'Pokémon ${i + 1}', value: i < list.length ? list[i] : '', options: speciesOptions(st), width: 400,
              onChanged: (v) => set(() { while (list.length <= i) { list.add(''); } list[i] = v; }))),
      ])),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('common.cancel'))),
        FilledButton(onPressed: () { _update({'opponent_preview': list.where((x) => x.isNotEmpty).toList()}); Navigator.pop(ctx); }, child: Text(tr('common.save')))],
    )));
  }

  Future<void> _editOpp(AppState st, List<Map<String, dynamic>> opp, int i) async {
    final o = Map<String, dynamic>.from(opp[i]);
    var moves = List<String>.from(o['revealed_moves'] ?? []);
    List<String> ls = o['species'] != '' ? await st.learnset(o['species']) : [];
    if (!mounted) return;
    await showDialog(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, set) => AlertDialog(
      title: const Text('Pokémon adversário (somente informações reveladas)'),
      content: SizedBox(width: 520, child: SingleChildScrollView(child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        PickField(label: 'Espécie', value: o['species'] ?? '', options: speciesOptions(st), width: 480, onChanged: (v) async { o['species'] = v; ls = await st.learnset(v); set(() {}); }),
        const SizedBox(height: SySpace.s8),
        Row(children: [const Text('HP %  '), Expanded(child: Slider(value: (o['hp_pct'] as num).toDouble(), min: 0, max: 100, divisions: 100, label: '${(o['hp_pct'] as num).round()}', onChanged: (v) => set(() => o['hp_pct'] = v)))]),
        Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
          SizedBox(width: 120, child: DropdownButtonFormField<String>(initialValue: o['status'] ?? '', decoration: const InputDecoration(labelText: 'Status'),
              items: _statuses.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) => o['status'] = (v ?? '').isEmpty ? null : v)),
          SizedBox(width: 140, child: DropdownButtonFormField<int?>(initialValue: o['active_slot'], decoration: const InputDecoration(labelText: 'Posição'),
              items: [const DropdownMenuItem(value: null, child: Text('Reserva')), for (var k = 0; k < (session!['format'] == 'doubles' ? 2 : 1); k++) DropdownMenuItem(value: k, child: Text('Ativo ${k + 1}'))],
              onChanged: (v) => o['active_slot'] = v)),
          PickField(label: 'Item revelado', value: o['item'] ?? '', options: st.itemNames, onChanged: (v) => o['item'] = v.isEmpty ? null : v),
          PickField(label: 'Habilidade revelada', value: o['ability'] ?? '', options: st.abilityNames, onChanged: (v) => o['ability'] = v.isEmpty ? null : v),
          FilterChip(label: const Text('Mega usada'), selected: o['mega'] == true, onSelected: (v) => set(() => o['mega'] = v)),
        ]),
        const SizedBox(height: SySpace.s8),
        Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
          for (var k = 0; k < 4; k++)
            PickField(label: 'Golpe revelado ${k + 1}', value: k < moves.length ? moves[k] : '', width: 230, options: {for (final m in ls) m: st.moveName(m)},
                onChanged: (v) { while (moves.length <= k) { moves.add(''); } moves[k] = v; }),
        ]),
      ]))),
      actions: [
        TextButton(onPressed: () { opp.removeAt(i); _update({'opponent': opp}); Navigator.pop(ctx); }, child: Text(tr('common.delete'))),
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('common.cancel'))),
        FilledButton(onPressed: () {
          moves = moves.where((m) => m.isNotEmpty).toList();
          o['revealed_moves'] = moves;
          if ((o['species'] as String).isEmpty) return;
          opp[i] = o;
          _update({'opponent': opp});
          Navigator.pop(ctx);
        }, child: Text(tr('common.save'))),
      ],
    )));
  }

  Future<void> _editMine(AppState st, List<Map<String, dynamic>> mine, int i, int slots) async {
    final m = Map<String, dynamic>.from(mine[i]);
    await showDialog(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, set) => AlertDialog(
      title: Text(st.speciesName(session!['team']['sets'][m['index']]['species'])),
      content: SizedBox(width: 420, child: Column(mainAxisSize: MainAxisSize.min, children: [
        Row(children: [const Text('HP %  '), Expanded(child: Slider(value: (m['hp_pct'] as num).toDouble(), min: 0, max: 100, divisions: 100, label: '${(m['hp_pct'] as num).round()}', onChanged: (v) => set(() => m['hp_pct'] = v)))]),
        Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
          SizedBox(width: 120, child: DropdownButtonFormField<String>(initialValue: m['status'] ?? '', decoration: const InputDecoration(labelText: 'Status'),
              items: _statuses.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(), onChanged: (v) => m['status'] = (v ?? '').isEmpty ? null : v)),
          SizedBox(width: 140, child: DropdownButtonFormField<int?>(initialValue: m['active_slot'], decoration: const InputDecoration(labelText: 'Posição'),
              items: [const DropdownMenuItem(value: null, child: Text('Reserva')), for (var k = 0; k < slots; k++) DropdownMenuItem(value: k, child: Text('Ativo ${k + 1}'))],
              onChanged: (v) => m['active_slot'] = v)),
          FilterChip(label: const Text('Levado à partida'), selected: m['brought'] == true, onSelected: (v) => set(() => m['brought'] = v)),
          FilterChip(label: const Text('Mega usada'), selected: m['mega'] == true, onSelected: (v) => set(() => m['mega'] = v)),
        ]),
      ])),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('common.cancel'))),
        FilledButton(onPressed: () {
          // posição única por slot
          for (final o in mine) { if (o != mine[i] && m['active_slot'] != null && o['active_slot'] == m['active_slot']) o['active_slot'] = null; }
          mine[i] = m; _update({'mine': mine}); Navigator.pop(ctx);
        }, child: Text(tr('common.save')))],
    )));
  }
}
