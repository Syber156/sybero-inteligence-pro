// Visão: análise de capturas e gravações, calibração de layout, OCR (plataforma), correção manual e aplicação na sessão.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:async';
import 'dart:io';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../core/app_state.dart';
import '../core/native.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';
import '../widgets/common.dart';

const _ocr = MethodChannel('sybero/ocr');
const _kinds = {'hp_bar': 'Barra de HP', 'sprite': 'Sprite', 'text': 'Texto', 'icon': 'Ícone'};

class VisionScreen extends StatefulWidget {
  const VisionScreen({super.key});
  @override
  State<VisionScreen> createState() => _VisionScreenState();
}

class _VisionScreenState extends State<VisionScreen> {
  List<dynamic> layouts = [];
  Map<String, dynamic>? layout; // edição local
  String? imagePath;
  Size? imageSize;
  Map<String, dynamic>? reading;
  List<dynamic> events = [];
  final Map<String, dynamic> corrections = {};
  String? selRegion;
  bool calibrating = false;
  String? error, info;
  final pathCtrl = TextEditingController();
  final textCtrl = TextEditingController();
  StreamSubscription<FileSystemEvent>? watch;
  String? watchDir;
  Map<String, dynamic>? libStats;

  @override
  void initState() { super.initState(); _load(); }
  @override
  void dispose() { watch?.cancel(); super.dispose(); }

  Future<void> _load() async {
    layouts = await Native.call('vision.layouts.list') as List;
    libStats = Map<String, dynamic>.from(await Native.call('vision.library.stats'));
    if (layout == null && layouts.isNotEmpty) layout = Map<String, dynamic>.from(layouts.first);
    if (mounted) setState(() {});
  }

  Future<void> _setImage(String p) async {
    final f = File(p);
    if (!await f.exists()) { setState(() => error = 'Arquivo não encontrado: $p'); return; }
    final img = await decodeImageFromList(await f.readAsBytes());
    setState(() { imagePath = p; imageSize = Size(img.width.toDouble(), img.height.toDouble()); reading = null; events = []; corrections.clear(); error = null; });
  }

  Future<void> _newLayout(String format) async {
    final aspect = imageSize == null ? 16 / 9 : imageSize!.width / imageSize!.height;
    final t = Map<String, dynamic>.from(await Native.call('vision.layout.template', {'format': format, 'aspect': aspect}));
    setState(() { layout = t; calibrating = true; selRegion = (t['regions'] as List).first['id']; });
  }

  Future<void> _saveLayout() async {
    try {
      layout!['validation'] = 'user_calibrated';
      if (imageSize != null) layout!['aspect'] = imageSize!.width / imageSize!.height;
      await Native.call('vision.layout.save', {'layout': layout});
      setState(() { calibrating = false; info = 'Layout salvo e marcado como calibrado pelo usuário.'; });
      _load();
    } catch (e) { setState(() => error = e.toString()); }
  }

  Future<void> _analyze() async {
    if (imagePath == null || layout == null) return;
    try {
      final r = await Native.call('vision.analyze', {'path': imagePath, 'layout_id': layout!['id']});
      setState(() { reading = Map<String, dynamic>.from(r['reading']); error = null; });
    } catch (e) { setState(() => error = e.toString()); }
  }

  /// OCR via API oficial da plataforma (Windows.Media.Ocr). Sem OCR disponível: entrada manual.
  Future<void> _ocrRegions() async {
    if (imagePath == null || layout == null) return;
    final rects = [for (final r in layout!['regions']) if (r['kind'] == 'text') {'id': r['id'], ...Map<String, dynamic>.from(r['rect'])}];
    try {
      final res = Map<String, dynamic>.from(await _ocr.invokeMethod('recognize', {'path': imagePath, 'regions': rects}));
      final lines = <String>[];
      final names = <String, String>{};
      res.forEach((id, v) { final l = List<String>.from(v); if (id == 'text') { lines.addAll(l); } else if (l.isNotEmpty) { names[id] = l.join(' '); } });
      textCtrl.text = lines.join('\n');
      for (final e in names.entries) {
        final m = await Native.call('vision.match_name', {'text': e.value, 'kind': 'species'}) as List;
        if (m.isNotEmpty && (m.first['score'] as num) >= 0.8) corrections[e.key.replaceAll('.name', '.sprite')] = m.first['id'];
      }
      await _parseText();
      setState(() => info = 'OCR concluído: ${lines.length} linha(s) de batalha, ${names.length} nome(s). Revise antes de aplicar.');
    } on MissingPluginException {
      setState(() => error = 'OCR indisponível nesta plataforma. Digite os textos manualmente.');
    } catch (e) { setState(() => error = 'OCR falhou: $e. Digite os textos manualmente.'); }
  }

  Future<void> _parseText() async {
    final lines = textCtrl.text.split('\n').map((e) => e.trim()).where((e) => e.isNotEmpty).toList();
    events = await Native.call('vision.parse_text', {'lines': lines}) as List;
    setState(() {});
  }

  Future<void> _apply() async {
    if (reading == null) return;
    try {
      final r = await Native.call('vision.apply', {'reading': reading, 'events': events, 'corrections': corrections});
      setState(() { info = 'Aplicado: ${(r['applied'] as List).length} item(ns). Pendente de confirmação: ${(r['pending'] as List).join(', ')}'; error = null; });
    } catch (e) { setState(() => error = e.toString()); }
  }

  Future<void> _sequence(String dir) async {
    final files = Directory(dir).listSync().whereType<File>().map((f) => f.path).where((p) => RegExp(r'\.(png|jpe?g)$', caseSensitive: false).hasMatch(p)).toList()..sort();
    if (files.isEmpty) { setState(() => error = 'Nenhuma imagem PNG/JPEG na pasta.'); return; }
    final r = await AppScope.of(context).run('Analisando ${files.length} frames', () async => await Native.call('vision.sequence', {'paths': files, 'layout_id': layout!['id']}));
    if (r != null) setState(() { info = 'Gravação: ${r['processed']} frames analisados, ${r['skipped']} repetidos ignorados.'; if (r['last'] != null) reading = Map<String, dynamic>.from(r['last']); });
  }

  /// Extrai frames de vídeo com ffmpeg instalado pelo usuário (opcional); sem ffmpeg, use uma pasta de capturas.
  Future<void> _extractVideo(String video) async {
    final out = Directory('${File(video).parent.path}${Platform.pathSeparator}sybero_frames_${DateTime.now().millisecondsSinceEpoch}')..createSync();
    try {
      final p = await Process.run('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-i', video, '-vf', 'fps=1', '${out.path}${Platform.pathSeparator}%05d.png']);
      if (p.exitCode != 0) throw p.stderr.toString();
      await _sequence(out.path);
    } catch (e) {
      setState(() => error = 'Não foi possível extrair frames (ffmpeg ausente ou falhou): $e. Alternativa: exporte capturas para uma pasta e use "Analisar pasta".');
    }
  }

  void _toggleWatch(AppState st, String dir) {
    if (watch != null) { watch!.cancel(); setState(() { watch = null; watchDir = null; }); return; }
    if (!st.liveAssistAuthorized) { setState(() => error = 'Monitoramento automático de capturas é assistência em tempo real: habilite-o em Configurações apenas em ambiente autorizado.'); return; }
    // Evento do sistema de arquivos (sem polling): cada nova captura salva pela ferramenta oficial do sistema é analisada.
    watch = Directory(dir).watch(events: FileSystemEvent.create).listen((ev) async {
      if (!RegExp(r'\.(png|jpe?g)$', caseSensitive: false).hasMatch(ev.path)) return;
      await Future.delayed(const Duration(milliseconds: 400)); // aguarda escrita completa
      await _setImage(ev.path);
      await _analyze();
    });
    setState(() => watchDir = dir);
  }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return ListView(padding: const EdgeInsets.all(SySpace.s24), children: [
      PageHeader('Visão', subtitle: 'Capturas e gravações: leitura de HP, sprites (templates aprendidos), textos via OCR do sistema. Leituras incertas exigem sua confirmação.', actions: [
        Text('Templates: ${libStats?['total'] ?? 0}', style: mono(context, color: context.sy.textSecondary)),
      ]),
      Banner2.warn(context, 'Coordenadas da interface do jogo não são pré-definidas: calibre o layout sobre uma captura real. Captura automática só em ambiente autorizado.'),
      const SizedBox(height: SySpace.s12),
      if (error != null) ...[Banner2.error(context, error!), const SizedBox(height: SySpace.s8)],
      if (info != null) ...[Banner2(info!, color: context.sy.primary), const SizedBox(height: SySpace.s8)],
      Panel(title: 'Fonte', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Row(children: [
          Expanded(child: TextField(controller: pathCtrl, decoration: const InputDecoration(labelText: 'Arquivo de imagem, pasta de frames ou vídeo'))),
          const SizedBox(width: SySpace.s8),
          OutlinedButton(onPressed: () => _setImage(pathCtrl.text.trim()), child: const Text('Abrir imagem')),
          const SizedBox(width: SySpace.s8),
          OutlinedButton(onPressed: layout == null ? null : () => _sequence(pathCtrl.text.trim()), child: const Text('Analisar pasta')),
          const SizedBox(width: SySpace.s8),
          OutlinedButton(onPressed: layout == null ? null : () => _extractVideo(pathCtrl.text.trim()), child: const Text('Vídeo (ffmpeg)')),
          const SizedBox(width: SySpace.s8),
          OutlinedButton(onPressed: layout == null ? null : () => _toggleWatch(st, pathCtrl.text.trim()), child: Text(watch == null ? 'Monitorar pasta' : 'Parar monitoramento')),
        ]),
        if (watchDir != null) Text('Monitorando $watchDir (eventos do sistema, sem polling)', style: Theme.of(context).textTheme.bodySmall),
        Text('Dica Windows: Win+Shift+S ou Xbox Game Bar (Win+Alt+PrtScn) salvam capturas por mecanismos oficiais do sistema.', style: Theme.of(context).textTheme.bodySmall),
      ])),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Layout', actions: [
        TextButton(onPressed: () => _newLayout('doubles'), child: const Text('Novo (Doubles)')),
        TextButton(onPressed: () => _newLayout('singles'), child: const Text('Novo (Singles)')),
        if (layout != null) TextButton(onPressed: () => setState(() { calibrating = !calibrating; selRegion ??= (layout!['regions'] as List).first['id']; }), child: Text(calibrating ? 'Concluir edição' : 'Calibrar')),
        if (calibrating) FilledButton(onPressed: _saveLayout, child: const Text('Salvar layout')),
      ], child: Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (layouts.isEmpty && layout == null) Text('Nenhum layout. Abra uma captura e crie um a partir do modelo.', style: Theme.of(context).textTheme.bodySmall),
        for (final l in layouts) ChoiceChip(label: Text('${l['name']} · ${l['validation']}'), selected: layout?['id'] == l['id'], onSelected: (_) => setState(() => layout = Map<String, dynamic>.from(l))),
        if (layout != null && calibrating) SizedBox(width: 240, child: DropdownButtonFormField<String>(initialValue: selRegion, decoration: const InputDecoration(labelText: 'Região a posicionar'),
            items: [for (final r in layout!['regions']) DropdownMenuItem(value: r['id'] as String, child: Text('${r['id']} (${_kinds[r['kind']]})'))], onChanged: (v) => setState(() => selRegion = v))),
        if (calibrating) Text('Arraste sobre a imagem para definir a região selecionada.', style: Theme.of(context).textTheme.bodySmall),
      ])),
      const SizedBox(height: SySpace.s12),
      if (imagePath != null && imageSize != null) _imagePanel(),
      const SizedBox(height: SySpace.s12),
      Row(children: [
        FilledButton(onPressed: imagePath == null || layout == null ? null : _analyze, child: const Text('Analisar imagem')),
        const SizedBox(width: SySpace.s8),
        OutlinedButton(onPressed: imagePath == null || layout == null ? null : _ocrRegions, child: const Text('Ler textos (OCR)')),
        const SizedBox(width: SySpace.s8),
        OutlinedButton(onPressed: reading == null ? null : _apply, child: const Text('Aplicar à partida')),
      ]),
      const SizedBox(height: SySpace.s12),
      if (reading != null) _readingPanel(st),
      const SizedBox(height: SySpace.s12),
      Panel(title: 'Texto de batalha (OCR ou digitado)', child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        TextField(controller: textCtrl, maxLines: 4, decoration: const InputDecoration(labelText: 'Uma mensagem por linha (ex.: The opposing Kingambit used Sucker Punch!)')),
        Align(alignment: Alignment.centerLeft, child: TextButton(onPressed: _parseText, child: const Text('Interpretar'))),
        for (final e in events) Text('${e['event']} (${e['side']}) · ${(e['resolved'] as List).map((x) => '${x[0]}=${x[1]['name']}').join(', ')} · confiança ${(e['confidence'] * 100).round()}%${(e['confidence'] as num) < 0.75 ? ' · requer confirmação' : ''}',
            style: mono(context, color: (e['confidence'] as num) < 0.75 ? context.sy.warning : null)),
        Text('Padrões de texto: série principal em inglês, não verificados para o Champions (editáveis via API vision.patterns.set).', style: Theme.of(context).textTheme.bodySmall),
      ])),
    ]);
  }

  Widget _imagePanel() {
    final ar = imageSize!.width / imageSize!.height;
    return Panel(title: 'Captura', padding: const EdgeInsets.all(SySpace.s8), child: LayoutBuilder(builder: (ctx, c) {
      final w = c.maxWidth.clamp(200.0, 1100.0).clamp(200.0, 520.0 * ar);
      final h = w / ar;
      Offset? start;
      return Center(child: SizedBox(width: w, height: h, child: GestureDetector(
        onPanStart: !calibrating ? null : (d) => start = d.localPosition,
        onPanUpdate: !calibrating ? null : (d) {
          final s = start; if (s == null || selRegion == null) return;
          final p = d.localPosition;
          final r = (layout!['regions'] as List).firstWhere((x) => x['id'] == selRegion);
          setState(() => r['rect'] = {
            'x': (s.dx < p.dx ? s.dx : p.dx).clamp(0, w) / w, 'y': (s.dy < p.dy ? s.dy : p.dy).clamp(0, h) / h,
            'w': ((p.dx - s.dx).abs() / w).clamp(0.002, 1.0), 'h': ((p.dy - s.dy).abs() / h).clamp(0.002, 1.0)});
        },
        child: Stack(fit: StackFit.expand, children: [
          Image.file(File(imagePath!), fit: BoxFit.fill, gaplessPlayback: true),
          if (layout != null) CustomPaint(painter: _RegionPainter(layout!['regions'] as List, reading, selRegion, context.sy)),
        ]),
      )));
    }));
  }

  Widget _readingPanel(AppState st) {
    final regs = (reading!['regions'] as List).cast<Map<String, dynamic>>();
    return Panel(title: 'Leituras', child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      for (final w in reading!['warnings']) Text('Aviso: $w', style: TextStyle(color: context.sy.warning, fontSize: SyType.secondary)),
      DataTable(columns: const [DataColumn(label: Text('Região')), DataColumn(label: Text('Leitura')), DataColumn(label: Text('Confiança')), DataColumn(label: Text('Correção / confirmação'))], rows: [
        for (final r in regs.where((r) => r['kind'] != 'text')) DataRow(cells: [
          DataCell(Text(r['id'], style: mono(context))),
          DataCell(Text(r['hp'] != null ? '${(r['hp']['pct'] as num).toStringAsFixed(1)}% (${r['hp']['color']})' : (r['matches'] as List).isEmpty ? 'sem template' : (r['matches'] as List).map((m) => '${st.speciesName(m[0])} ${((m[1] as num) * 100).round()}%').join(' · '))),
          DataCell(Text('${((r['confidence'] as num) * 100).round()}%${r['needs_confirmation'] == true ? ' · confirmar' : ''}', style: mono(context, color: r['needs_confirmation'] == true ? context.sy.warning : context.sy.success))),
          DataCell(r['kind'] == 'hp_bar'
              ? SizedBox(width: 120, child: TextFormField(initialValue: corrections[r['id']]?.toString() ?? '', decoration: const InputDecoration(hintText: 'HP % correto'),
                  onChanged: (v) { final n = double.tryParse(v); if (n == null) { corrections.remove(r['id']); } else { corrections[r['id']] = n.clamp(0, 100); } }))
              : Row(mainAxisSize: MainAxisSize.min, children: [
                  PickField(label: r['kind'] == 'sprite' ? 'Espécie' : 'Rótulo', value: corrections[r['id']] ?? '', options: r['kind'] == 'sprite' ? speciesOptions(st) : const {'rain': 'Chuva', 'sun': 'Sol', 'sand': 'Areia', 'snow': 'Neve'},
                      width: 180, onChanged: (v) => setState(() => v.isEmpty ? corrections.remove(r['id']) : corrections[r['id']] = v)),
                  IconButton(tooltip: 'Ensinar template com esta correção', icon: const Icon(Icons.school_outlined, size: 16), onPressed: corrections[r['id']] == null ? null : () async {
                    try { await Native.call('vision.learn', {'region_id': r['id'], 'label': corrections[r['id']], 'layout_id': layout!['id']}); _load(); setState(() => info = 'Template aprendido para ${r['id']}.'); }
                    catch (e) { setState(() => error = e.toString()); }
                  }),
                ])),
        ]),
      ]),
    ]));
  }
}

class _RegionPainter extends CustomPainter {
  final List regions;
  final Map<String, dynamic>? reading;
  final String? sel;
  final SyColors c;
  _RegionPainter(this.regions, this.reading, this.sel, this.c);
  @override
  void paint(Canvas canvas, Size size) {
    for (final r in regions) {
      final rect = r['rect'];
      final rr = Rect.fromLTWH(rect['x'] * size.width, rect['y'] * size.height, rect['w'] * size.width, rect['h'] * size.height);
      final rd = (reading?['regions'] as List?)?.firstWhere((x) => x['id'] == r['id'], orElse: () => null);
      final color = r['id'] == sel ? c.primary : rd == null ? c.textSecondary : rd['needs_confirmation'] == true ? c.warning : c.success;
      canvas.drawRect(rr, Paint()..style = PaintingStyle.stroke..strokeWidth = r['id'] == sel ? 2 : 1..color = color);
      final tp = TextPainter(text: TextSpan(text: r['id'], style: TextStyle(color: color, fontSize: 10, backgroundColor: c.background.withValues(alpha: 0.7))), textDirection: TextDirection.ltr)..layout();
      tp.paint(canvas, rr.topLeft.translate(0, -12));
    }
  }
  @override
  bool shouldRepaint(covariant _RegionPainter old) => true;
}
