// Meta Intelligence: importação validada, separação por formato e transparência da fonte.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:io';
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';

class MetaScreen extends StatefulWidget {
  const MetaScreen({super.key});
  @override
  State<MetaScreen> createState() => _MetaScreenState();
}

class _MetaScreenState extends State<MetaScreen> {
  String format = 'doubles';
  Map<String, dynamic>? top;
  List<dynamic> sets = [];
  final path = TextEditingController();

  @override
  void initState() { super.initState(); _load(); }
  Future<void> _load() async {
    top = Map<String, dynamic>.from(await Native.call('meta.top', {'format': format, 'limit': 40}));
    sets = await Native.call('meta.list') as List;
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      const PageHeader('Meta atual', subtitle: 'Somente dados importados de fontes verificadas ou autorizadas. O aplicativo não gera estatísticas.'),
      Panel(title: 'Importar dataset de meta (JSON versionado)', child: Row(children: [
        Expanded(child: TextField(controller: path, decoration: const InputDecoration(labelText: 'Caminho do arquivo .json'))),
        const SizedBox(width: SySpace.s8),
        FilledButton(onPressed: () async {
          await st.run('Importando meta', () async => Native.call('meta.import', {'json': await File(path.text).readAsString(), 'strict': true}));
          _load();
        }, child: Text(tr('common.import'))),
      ])),
      if (st.error != null) ...[const SizedBox(height: SySpace.s8), Banner2.error(context, st.error!)],
      const SizedBox(height: SySpace.s12),
      SegmentedButton<String>(segments: const [ButtonSegment(value: 'singles', label: Text('Singles')), ButtonSegment(value: 'doubles', label: Text('Doubles'))],
          selected: {format}, onSelectionChanged: (v) { format = v.first; _load(); }),
      const SizedBox(height: SySpace.s12),
      if (top == null) const LinearProgressIndicator(minHeight: 2)
      else if (top!['available'] != true) Panel(child: EmptyState('${top!['message']} Formato esperado documentado em docs/meta-format.md.', icon: Icons.query_stats_outlined))
      else Panel(title: 'Uso · ${top!['info']['source']} · ${top!['info']['period']} · qualidade ${top!['info']['quality']}', child: DataTable(columns: const [DataColumn(label: Text('#')), DataColumn(label: Text('Pokémon')), DataColumn(label: Text('Uso'))], rows: [
        for (var i = 0; i < (top!['top'] as List).length; i++) DataRow(cells: [
          DataCell(Text('${i + 1}', style: mono(context))), DataCell(Text(st.speciesName(top!['top'][i][0]))), DataCell(Text('${((top!['top'][i][1] as num) * 100).toStringAsFixed(1)}%', style: mono(context))),
        ]),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Datasets importados', child: sets.isEmpty ? const EmptyState('Nenhum dataset de meta importado.') : Column(children: [
        for (final m in sets) KV('${m['format']} · ${m['regulation']} · ${m['period']}', '${m['source']} · coletado ${m['collected_at']} · ${m['quality']}'),
      ])),
    ]);
  }
}
