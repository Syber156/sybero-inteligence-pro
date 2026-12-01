// Sybero Inteligence Pro — Desktop Edition.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:io';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'core/app_state.dart';
import 'core/native.dart';
import 'l10n/strings.dart';
import 'screens/battle.dart';
import 'screens/builder.dart';
import 'screens/calc.dart';
import 'screens/inventory.dart';
import 'screens/meta.dart';
import 'screens/misc.dart';
import 'screens/teams.dart';
import 'screens/vision.dart';
import 'theme/theme.dart';
import 'theme/tokens.g.dart';

String dataDir() {
  final base = Platform.isWindows ? (Platform.environment['APPDATA'] ?? '.') : '${Platform.environment['HOME'] ?? '.'}/.local/share';
  final d = Directory('$base${Platform.pathSeparator}SyberoInteligencePro');
  d.createSync(recursive: true);
  return d.path;
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final state = AppState();
  String? fatal;
  try {
    await Native.init('${dataDir()}${Platform.pathSeparator}sybero.db');
    await state.load();
  } catch (e) {
    fatal = e.toString();
  }
  runApp(AppScope(state: state, child: SyberoApp(fatal: fatal)));
}

class SyberoApp extends StatelessWidget {
  final String? fatal;
  const SyberoApp({super.key, this.fatal});
  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    return MaterialApp(
      title: SyBrand.name,
      debugShowCheckedModeBanner: false,
      theme: buildTheme(SyColors.light),
      darkTheme: buildTheme(SyColors.dark),
      themeMode: st.themeMode,
      home: fatal != null ? _Fatal(fatal!) : const Shell(),
    );
  }
}

class _Fatal extends StatelessWidget {
  final String msg;
  const _Fatal(this.msg);
  @override
  Widget build(BuildContext context) => Scaffold(body: Center(child: SizedBox(width: 520, child: Column(mainAxisSize: MainAxisSize.min, children: [
        Image.asset('assets/brand/logo-64.png', width: 48),
        const SizedBox(height: SySpace.s12),
        Text('Não foi possível iniciar o motor', style: Theme.of(context).textTheme.headlineSmall),
        const SizedBox(height: SySpace.s8),
        SelectableText(msg, textAlign: TextAlign.center),
        const SizedBox(height: SySpace.s8),
        const Text('Verifique se sybero_native.dll está na pasta do executável. Reinstale o aplicativo se necessário.'),
      ]))));
}

class _NavItem { final String key; final IconData icon; const _NavItem(this.key, this.icon); }

const _items = [
  _NavItem('nav.overview', Icons.space_dashboard_outlined), _NavItem('nav.battle', Icons.sports_esports_outlined), _NavItem('nav.builder', Icons.construction_outlined),
  _NavItem('nav.teams', Icons.groups_outlined), _NavItem('nav.inventory', Icons.inventory_2_outlined), _NavItem('nav.meta', Icons.query_stats_outlined),
  _NavItem('nav.calc', Icons.calculate_outlined), _NavItem('nav.sim', Icons.play_circle_outline), _NavItem('nav.training', Icons.school_outlined),
  _NavItem('nav.history', Icons.history), _NavItem('nav.vision', Icons.center_focus_strong_outlined), _NavItem('nav.settings', Icons.settings_outlined),
];

Widget _screen(int i) => switch (i) {
      0 => const OverviewScreen(), 1 => const BattleScreen(), 2 => const BuilderScreen(), 3 => const TeamsScreen(), 4 => const InventoryScreen(),
      5 => const MetaScreen(), 6 => const CalcScreen(), 7 => const SimulatorScreen(), 8 => const TrainingScreen(), 9 => const HistoryScreen(), 10 => const VisionScreen(), _ => const SettingsScreen(),
    };

class Shell extends StatelessWidget {
  const Shell({super.key});
  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    final c = context.sy;
    final width = MediaQuery.sizeOf(context).width;
    final compact = st.compactNav || width < 1100;
    return CallbackShortcuts(
      bindings: {
        for (var i = 0; i < 9; i++) SingleActivator(LogicalKeyboardKey(LogicalKeyboardKey.digit1.keyId + i), control: true): () => st.go(i),
        const SingleActivator(LogicalKeyboardKey.keyB, control: true): st.toggleNav,
        const SingleActivator(LogicalKeyboardKey.escape): Native.cancel,
      },
      child: Focus(autofocus: true, child: Scaffold(
        body: Column(children: [
          // Barra superior compacta
          Container(height: 44, padding: const EdgeInsets.symmetric(horizontal: SySpace.s12),
            decoration: BoxDecoration(color: c.surface, border: Border(bottom: BorderSide(color: c.border))),
            child: Row(children: [
              IconButton(tooltip: 'Recolher menu (Ctrl+B)', icon: const Icon(Icons.menu, size: 18), onPressed: st.toggleNav),
              Image.asset('assets/brand/logo-64.png', width: 22, height: 22),
              const SizedBox(width: SySpace.s8),
              const Text(SyBrand.name, style: TextStyle(fontWeight: FontWeight.w600, fontSize: SyType.body)),
              const SizedBox(width: SySpace.s8),
              Text(SyBrand.slogan, style: Theme.of(context).textTheme.bodySmall),
              const Spacer(),
              Text(S.t(_items[st.nav].key), style: Theme.of(context).textTheme.bodySmall),
            ])),
          Expanded(child: Row(children: [
            // Menu lateral recolhível
            Container(width: compact ? 56 : 208, decoration: BoxDecoration(color: c.surface, border: Border(right: BorderSide(color: c.border))),
              child: ListView(padding: const EdgeInsets.symmetric(vertical: SySpace.s8), children: [
                for (var i = 0; i < _items.length; i++)
                  Tooltip(message: compact ? S.t(_items[i].key) : '', waitDuration: const Duration(milliseconds: 400), child: InkWell(
                    onTap: () => st.go(i),
                    child: Container(height: 36, margin: const EdgeInsets.symmetric(horizontal: SySpace.s8, vertical: 1), padding: const EdgeInsets.symmetric(horizontal: SySpace.s8),
                      decoration: BoxDecoration(color: st.nav == i ? c.elevated : null, borderRadius: BorderRadius.circular(SyRadius.sm),
                          border: Border(left: BorderSide(color: st.nav == i ? c.primary : Colors.transparent, width: 2))),
                      child: Row(children: [
                        Icon(_items[i].icon, size: 18, color: st.nav == i ? c.primaryText : c.textSecondary),
                        if (!compact) ...[const SizedBox(width: SySpace.s12), Expanded(child: Text(S.t(_items[i].key), overflow: TextOverflow.ellipsis, style: TextStyle(color: st.nav == i ? c.textPrimary : c.textSecondary)))],
                      ])),
                  )),
              ])),
            Expanded(child: KeyedSubtree(key: ValueKey(st.nav), child: _screen(st.nav))),
          ])),
          // Barra de status
          Container(height: 24, padding: const EdgeInsets.symmetric(horizontal: SySpace.s12),
            decoration: BoxDecoration(color: c.surface, border: Border(top: BorderSide(color: c.border))),
            child: Row(children: [
              if (st.busy) const SizedBox(width: 10, height: 10, child: CircularProgressIndicator(strokeWidth: 1.5)),
              if (st.busy) const SizedBox(width: SySpace.s8),
              Expanded(child: Text(st.status, style: mono(context, size: 11, color: st.error != null ? c.dangerText : c.textSecondary), overflow: TextOverflow.ellipsis)),
              Text('${st.info['dataset']?['dataset_id'] ?? ''} · ${st.profile} · Esc cancela análise', style: mono(context, size: 11, color: c.textSecondary)),
            ])),
        ]),
      )),
    );
  }
}
