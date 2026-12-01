// Inventário pessoal ilimitado: cadastro, edição, busca, filtros, duplicatas, importação/exportação.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:convert';
import 'dart:io';
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';

class InventoryScreen extends StatefulWidget {
  const InventoryScreen({super.key});
  @override
  State<InventoryScreen> createState() => _InventoryScreenState();
}

class _InventoryScreenState extends State<InventoryScreen> {
  List<dynamic> items = [];
  String query = '';
  bool onlyAvailable = false;
  Set<String> dupIds = {};
  int page = 0;
  static const pageSize = 100;

  @override
  void initState() { super.initState(); _load(); }

  Future<void> _load() async {
    items = await Native.call('inventory.list', {'filter': {'text': query.isEmpty ? null : query, 'only_available': onlyAvailable, 'limit': pageSize, 'offset': page * pageSize}}) as List;
    final d = await Native.call('inventory.duplicates') as List;
    dupIds = {for (final g in d) for (final x in g) x as String};
    if (mounted) setState(() {});
  }

  Future<void> _edit([Map<String, dynamic>? m]) async {
    var set = m == null ? PSet() : PSet.fromJson(Map<String, dynamic>.from(m['set']));
    var notes = m?['notes'] ?? '';
    var available = m?['available'] ?? true;
    await showDialog(context: context, builder: (ctx) => StatefulBuilder(builder: (ctx, s) => AlertDialog(
      title: Text(m == null ? 'Adicionar Pokémon' : 'Editar Pokémon'),
      content: SizedBox(width: 820, child: SingleChildScrollView(child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
        SetEditor(set: set, onChanged: (v) => set = v),
        const SizedBox(height: SySpace.s12),
        TextFormField(initialValue: notes, decoration: const InputDecoration(labelText: 'Observações / recursos necessários'), onChanged: (v) => notes = v),
        Row(children: [Checkbox(value: available, onChanged: (v) => s(() => available = v ?? true)), const Text('Disponível')]),
      ]))),
      actions: [
        TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('common.cancel'))),
        FilledButton(onPressed: () async {
          if (set.species.isEmpty) return;
          await Native.call('inventory.upsert', {'mon': {'id': m?['id'] ?? '', 'set': set.toJson(), 'notes': notes, 'available': available, 'resources_needed': []}});
          if (ctx.mounted) Navigator.pop(ctx);
          _load();
        }, child: Text(tr('common.save'))),
      ],
    )));
  }

  String get _dir { final d = Directory('${Platform.environment['USERPROFILE'] ?? Platform.environment['HOME'] ?? '.'}${Platform.pathSeparator}Documents'); return d.existsSync() ? d.path : '.'; }

  Future<void> _export() async {
    final all = await Native.call('inventory.list', {'filter': {'limit': 4294967295}});
    final f = File('$_dir${Platform.pathSeparator}sybero-inventario.json');
    await f.writeAsString(const JsonEncoder.withIndent('  ').convert({'schema': 1, 'mons': all}));
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('Exportado: ${f.path}')));
  }

  Future<void> _import() async {
    final ctrl = TextEditingController(text: '$_dir${Platform.pathSeparator}sybero-inventario.json');
    await showDialog(context: context, builder: (ctx) => AlertDialog(
      title: const Text('Importar inventário (JSON)'),
      content: SizedBox(width: 520, child: TextField(controller: ctrl, decoration: const InputDecoration(labelText: 'Caminho do arquivo'))),
      actions: [TextButton(onPressed: () => Navigator.pop(ctx), child: Text(tr('common.cancel'))), FilledButton(onPressed: () async {
        final st = AppScope.of(context);
        await st.run('Importando inventário', () async {
          final j = jsonDecode(await File(ctrl.text).readAsString());
          return Native.call('inventory.import', {'mons': j['mons'] ?? j});
        });
        if (ctx.mounted) Navigator.pop(ctx);
        _load();
      }, child: Text(tr('common.import')))],
    ));
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      PageHeader('Inventário', subtitle: 'Cadastro local. Nenhum acesso a contas ou dados privados do jogo.', actions: [
        OutlinedButton(onPressed: _import, child: Text(tr('common.import'))),
        OutlinedButton(onPressed: _export, child: Text(tr('common.export'))),
        FilledButton(onPressed: () => _edit(), child: Text(tr('common.add'))),
      ]),
      if (st.error != null) Banner2.error(context, st.error!),
      Row(children: [
        SizedBox(width: 320, child: TextField(decoration: InputDecoration(labelText: tr('common.search'), prefixIcon: const Icon(Icons.search, size: 16)), onChanged: (v) { query = v; page = 0; _load(); })),
        const SizedBox(width: SySpace.s12),
        FilterChip(label: const Text('Somente disponíveis'), selected: onlyAvailable, onSelected: (v) { onlyAvailable = v; _load(); }),
        const Spacer(),
        if (dupIds.isNotEmpty) Text('${dupIds.length} exemplares em grupos duplicados', style: TextStyle(color: context.sy.warning)),
      ]),
      const SizedBox(height: SySpace.s12),
      Panel(padding: EdgeInsets.zero, child: items.isEmpty ? EmptyState(tr('common.empty'), action: OutlinedButton(onPressed: () => _edit(), child: Text(tr('common.add')))) : DataTable(columns: const [
        DataColumn(label: Text('Pokémon')), DataColumn(label: Text('Tipos')), DataColumn(label: Text('Habilidade')), DataColumn(label: Text('Item')), DataColumn(label: Text('Natureza')),
        DataColumn(label: Text('Golpes')), DataColumn(label: Text('Status')), DataColumn(label: Text('')),
      ], rows: [
        for (final m in items) DataRow(cells: [
          DataCell(Text(st.speciesName(m['set']['species']))),
          DataCell(Row(children: [for (final t in st.speciesById(m['set']['species'])?.types ?? <String>[]) TypeBadge(t)])),
          DataCell(Text(st.abilityNames[m['set']['ability']] ?? m['set']['ability'])),
          DataCell(Text(st.itemNames[m['set']['item']] ?? (m['set']['item'] ?? '—'))),
          DataCell(Text(st.natureNames[m['set']['nature']] ?? m['set']['nature'])),
          DataCell(Text((m['set']['moves'] as List).join(', '), style: mono(context))),
          DataCell(Text(dupIds.contains(m['id']) ? 'Duplicado' : (m['available'] == true ? 'Disponível' : 'Indisponível'), style: TextStyle(color: dupIds.contains(m['id']) ? context.sy.warning : null))),
          DataCell(Row(children: [
            IconButton(icon: const Icon(Icons.edit_outlined, size: 16), tooltip: tr('common.edit'), onPressed: () => _edit(Map<String, dynamic>.from(m))),
            IconButton(icon: const Icon(Icons.delete_outline, size: 16), tooltip: tr('common.delete'), onPressed: () async { await Native.call('inventory.delete', {'id': m['id']}); _load(); }),
          ])),
        ]),
      ])),
      Row(mainAxisAlignment: MainAxisAlignment.end, children: [
        TextButton(onPressed: page == 0 ? null : () { page--; _load(); }, child: const Text('Anterior')),
        Text('Página ${page + 1}', style: Theme.of(context).textTheme.bodySmall),
        TextButton(onPressed: items.length < pageSize ? null : () { page++; _load(); }, child: const Text('Próxima')),
      ]),
    ]);
  }
}
