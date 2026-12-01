// Estado global da interface e cache de dados do motor.
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import '../l10n/strings.dart';
import 'native.dart';

class SpeciesInfo {
  final String id, name;
  final List<String> types;
  final List<String> abilities;
  final Map<String, dynamic> base;
  final bool isMega;
  SpeciesInfo(this.id, this.name, this.types, this.abilities, this.base, this.isMega);
}

class AppState extends ChangeNotifier {
  ThemeMode themeMode = ThemeMode.system;
  int nav = 0;
  bool compactNav = false;
  String status = '';
  bool busy = false;
  String? error;
  Map<String, dynamic> info = {};
  List<SpeciesInfo> species = [];
  Map<String, String> itemNames = {}, abilityNames = {}, natureNames = {};
  final Map<String, List<String>> _learnsets = {};
  final Map<String, Map<String, dynamic>> _moves = {};
  String profile = 'ultra_lite';
  bool liveAssistAuthorized = false;

  Future<void> load() async {
    info = Map<String, dynamic>.from(await Native.call('app.info'));
    final sp = await Native.call('data.species_search', {'query': '', 'limit': 5000});
    species = [for (final s in sp) SpeciesInfo(s['id'], s['name'], List<String>.from(s['types']), List<String>.from(s['abilities']), Map<String, dynamic>.from(s['base']), s['is_mega'] == true)];
    itemNames = {for (final i in await Native.call('data.items')) i['id'] as String: i['name'] as String};
    abilityNames = {for (final i in await Native.call('data.abilities')) i['id'] as String: i['name'] as String};
    for (final m in await Native.call('data.moves')) { _moves[m['id']] = Map<String, dynamic>.from(m); }
    natureNames = {for (final i in await Native.call('data.natures')) i['id'] as String: i['name'] as String};
    themeMode = switch (await _setting('theme')) { 'dark' => ThemeMode.dark, 'light' => ThemeMode.light, _ => ThemeMode.system };
    S.lang = await _setting('lang') ?? 'pt';
    profile = await _setting('profile') ?? 'ultra_lite';
    liveAssistAuthorized = await _setting('live_assist_authorized') == 'true';
    status = S.t('status.offline');
    notifyListeners();
  }

  Future<String?> _setting(String k) async => (await Native.call('settings.get', {'key': k})) as String?;
  Future<void> setSetting(String k, String v) async { await Native.call('settings.set', {'key': k, 'value': v}); }

  SpeciesInfo? speciesById(String id) {
    final k = id.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]'), '');
    for (final s in species) { if (s.id == k) return s; }
    return null;
  }
  String speciesName(String id) => speciesById(id)?.name ?? id;

  Future<List<String>> learnset(String species) async {
    final k = species.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]'), '');
    if (_learnsets.containsKey(k)) return _learnsets[k]!;
    final r = await Native.call('data.species', {'id': k});
    final ls = List<String>.from(r['learnset']);
    _learnsets[k] = ls;
    final missing = ls.where((m) => !_moves.containsKey(m)).toList();
    if (missing.isNotEmpty) {
      for (final m in await Native.call('data.moves', {'ids': missing})) { _moves[m['id']] = Map<String, dynamic>.from(m); }
    }
    return ls;
  }
  Map<String, dynamic>? move(String id) => _moves[id.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]'), '')];
  String moveName(String id) => move(id)?['name'] ?? id;

  /// Executa operação longa com indicador de status e tratamento de erro visível.
  Future<T?> run<T>(String label, Future<T> Function() f) async {
    busy = true; error = null; status = label; notifyListeners();
    try {
      final r = await f();
      status = S.t('status.ready');
      return r;
    } catch (e) {
      error = e.toString(); status = 'Erro: $e';
      return null;
    } finally {
      busy = false; notifyListeners();
    }
  }

  void go(int i) { nav = i; notifyListeners(); }
  void toggleNav() { compactNav = !compactNav; notifyListeners(); }
  Future<void> setTheme(ThemeMode m) async { themeMode = m; await setSetting('theme', m.name); notifyListeners(); }
  Future<void> setLang(String l) async { S.lang = l; await setSetting('lang', l); notifyListeners(); }
  Future<void> setProfile(String p) async { profile = p; await setSetting('profile', p); notifyListeners(); }
  Future<void> setLiveAssist(bool v) async { liveAssistAuthorized = v; await setSetting('live_assist_authorized', '$v'); notifyListeners(); }
}

class AppScope extends InheritedNotifier<AppState> {
  const AppScope({super.key, required AppState state, required super.child}) : super(notifier: state);
  static AppState of(BuildContext c) => c.dependOnInheritedWidgetOfExactType<AppScope>()!.notifier!;
}

/// Modelo editável de um set (espelha PokemonSet do motor).
class PSet {
  String species, ability, nature;
  String? item;
  Map<String, int> sp;
  List<String> moves;
  PSet({this.species = '', this.ability = '', this.item, this.nature = 'serious', Map<String, int>? sp, List<String>? moves})
      : sp = sp ?? {'hp': 0, 'atk': 0, 'def': 0, 'spa': 0, 'spd': 0, 'spe': 0}, moves = moves ?? [];
  factory PSet.fromJson(Map<String, dynamic> j) => PSet(species: j['species'] ?? '', ability: j['ability'] ?? '', item: j['item'], nature: j['nature'] ?? 'serious',
      sp: Map<String, int>.from((j['sp'] ?? {}).map((k, v) => MapEntry(k as String, (v as num).toInt()))), moves: List<String>.from(j['moves'] ?? []));
  Map<String, dynamic> toJson() => {'species': species, 'ability': ability, 'item': (item == null || item!.isEmpty) ? null : item, 'nature': nature,
      'sp': {for (final k in ['hp', 'atk', 'def', 'spa', 'spd', 'spe']) k: sp[k] ?? 0}, 'moves': moves.where((m) => m.isNotEmpty).toList()};
  PSet copy() => PSet.fromJson(toJson());
  int get spTotal => sp.values.fold(0, (a, b) => a + b);
}
