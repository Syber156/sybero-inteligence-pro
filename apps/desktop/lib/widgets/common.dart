// Componentes de interface reutilizáveis (Design System).
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import '../core/app_state.dart';
import '../l10n/strings.dart';
import '../theme/theme.dart';
import '../theme/tokens.g.dart';

class Panel extends StatelessWidget {
  final String? title;
  final List<Widget> actions;
  final Widget child;
  final EdgeInsets padding;
  const Panel({super.key, this.title, this.actions = const [], required this.child, this.padding = const EdgeInsets.all(SySpace.s12)});
  @override
  Widget build(BuildContext context) {
    final c = context.sy;
    return Container(
      decoration: BoxDecoration(color: c.surface, border: Border.all(color: c.border), borderRadius: BorderRadius.circular(SyRadius.md)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (title != null)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: SySpace.s12, vertical: SySpace.s8),
            decoration: BoxDecoration(border: Border(bottom: BorderSide(color: c.border))),
            child: Row(children: [Expanded(child: Text(title!, style: Theme.of(context).textTheme.titleSmall)), ...actions]),
          ),
        Padding(padding: padding, child: child),
      ]),
    );
  }
}

class PageHeader extends StatelessWidget {
  final String title;
  final String? subtitle;
  final List<Widget> actions;
  const PageHeader(this.title, {super.key, this.subtitle, this.actions = const []});
  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: SySpace.s16),
        child: Row(children: [
          Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(title, style: Theme.of(context).textTheme.titleLarge),
            if (subtitle != null) Padding(padding: const EdgeInsets.only(top: SySpace.s4), child: Text(subtitle!, style: Theme.of(context).textTheme.bodySmall)),
          ])),
          ...actions.map((a) => Padding(padding: const EdgeInsets.only(left: SySpace.s8), child: a)),
        ]),
      );
}

class EmptyState extends StatelessWidget {
  final String message;
  final Widget? action;
  final IconData icon;
  const EmptyState(this.message, {super.key, this.action, this.icon = Icons.inbox_outlined});
  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.all(SySpace.s24),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, size: 28, color: context.sy.textSecondary),
          const SizedBox(height: SySpace.s8),
          Text(message, textAlign: TextAlign.center, style: Theme.of(context).textTheme.bodySmall),
          if (action != null) Padding(padding: const EdgeInsets.only(top: SySpace.s12), child: action!),
        ]),
      );
}

class Banner2 extends StatelessWidget {
  final String text;
  final Color color;
  final IconData icon;
  const Banner2(this.text, {super.key, required this.color, this.icon = Icons.info_outline});
  factory Banner2.warn(BuildContext c, String t) => Banner2(t, color: c.sy.warning, icon: Icons.warning_amber_outlined);
  factory Banner2.error(BuildContext c, String t) => Banner2(t, color: c.sy.dangerText, icon: Icons.error_outline);
  @override
  Widget build(BuildContext context) => Container(
        padding: const EdgeInsets.symmetric(horizontal: SySpace.s12, vertical: SySpace.s8),
        decoration: BoxDecoration(border: Border.all(color: color), borderRadius: BorderRadius.circular(SyRadius.sm), color: context.sy.surface),
        child: Row(children: [Icon(icon, size: 16, color: color), const SizedBox(width: SySpace.s8), Expanded(child: Text(text, style: TextStyle(color: context.sy.textPrimary, fontSize: SyType.secondary)))]),
      );
}

const Map<String, int> _typeColors = {
  'Normal': 0xFF9099A1, 'Fire': 0xFFE8743B, 'Water': 0xFF3D8BDB, 'Electric': 0xFFE5C531, 'Grass': 0xFF4FA845, 'Ice': 0xFF5EC4C4,
  'Fighting': 0xFFC2364F, 'Poison': 0xFFA05EC9, 'Ground': 0xFFC98B4F, 'Flying': 0xFF8AA6DE, 'Psychic': 0xFFE8668E, 'Bug': 0xFF90B22E,
  'Rock': 0xFFB5A570, 'Ghost': 0xFF5D6CB8, 'Dragon': 0xFF1A6DC9, 'Dark': 0xFF5A5366, 'Steel': 0xFF5A8EA1, 'Fairy': 0xFFE494E0,
};

class TypeBadge extends StatelessWidget {
  final String type;
  const TypeBadge(this.type, {super.key});
  @override
  Widget build(BuildContext context) {
    final col = Color(_typeColors[type] ?? 0xFF8B949E);
    return Container(
      margin: const EdgeInsets.only(right: SySpace.s4),
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      decoration: BoxDecoration(border: Border.all(color: col), borderRadius: BorderRadius.circular(SyRadius.xs)),
      child: Text(type, style: TextStyle(fontSize: 11, color: context.sy.textPrimary)),
    );
  }
}

class Meter extends StatelessWidget {
  final double value; // 0..1
  final Color? color;
  final double height;
  const Meter(this.value, {super.key, this.color, this.height = 6});
  @override
  Widget build(BuildContext context) {
    final c = context.sy;
    final v = value.clamp(0.0, 1.0);
    final col = color ?? (v > 0.5 ? c.success : v > 0.2 ? c.warning : c.danger);
    return ClipRRect(
      borderRadius: BorderRadius.circular(SyRadius.xs),
      child: SizedBox(height: height, child: Stack(children: [Container(color: c.elevated), FractionallySizedBox(widthFactor: v, child: Container(color: col))])),
    );
  }
}

class KV extends StatelessWidget {
  final String k;
  final String v;
  const KV(this.k, this.v, {super.key});
  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(children: [SizedBox(width: 140, child: Text(k, style: Theme.of(context).textTheme.bodySmall)), Expanded(child: Text(v, style: mono(context)))]),
      );
}

/// Campo com autocompletar sobre uma lista (id -> nome).
class PickField extends StatelessWidget {
  final String label;
  final String value;
  final Map<String, String> options;
  final ValueChanged<String> onChanged;
  final double width;
  const PickField({super.key, required this.label, required this.value, required this.options, required this.onChanged, this.width = 200});
  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: width,
      child: Autocomplete<MapEntry<String, String>>(
        key: ValueKey('$label-$value'),
        initialValue: TextEditingValue(text: options[value] ?? value),
        displayStringForOption: (e) => e.value,
        optionsBuilder: (t) {
          final q = t.text.toLowerCase();
          return options.entries.where((e) => q.isEmpty || e.value.toLowerCase().contains(q) || e.key.contains(q)).take(40);
        },
        onSelected: (e) => onChanged(e.key),
        fieldViewBuilder: (ctx, ctrl, focus, onSubmit) => TextField(
          controller: ctrl, focusNode: focus,
          decoration: InputDecoration(labelText: label),
          onSubmitted: (_) => onSubmit(),
          onEditingComplete: () { if (ctrl.text.isEmpty) onChanged(''); },
        ),
      ),
    );
  }
}

Map<String, String> speciesOptions(AppState s) => {for (final x in s.species.where((x) => !x.isMega)) x.id: x.name};

/// Editor completo de set (espécie, habilidade, item, natureza, Stat Points, golpes).
class SetEditor extends StatefulWidget {
  final PSet set;
  final ValueChanged<PSet> onChanged;
  final int spMaxTotal, spMaxStat;
  const SetEditor({super.key, required this.set, required this.onChanged, this.spMaxTotal = 66, this.spMaxStat = 32});
  @override
  State<SetEditor> createState() => _SetEditorState();
}

class _SetEditorState extends State<SetEditor> {
  List<String> _learnset = [];
  late PSet s;

  @override
  void initState() { super.initState(); s = widget.set.copy(); _loadLs(); }

  @override
  void didUpdateWidget(covariant SetEditor old) {
    super.didUpdateWidget(old);
    if (old.set.species != widget.set.species) { s = widget.set.copy(); _loadLs(); }
  }

  Future<void> _loadLs() async {
    if (s.species.isEmpty) return;
    final st = AppScope.of(context);
    final ls = await st.learnset(s.species);
    if (mounted) setState(() => _learnset = ls);
  }

  void _emit() { widget.onChanged(s.copy()); setState(() {}); }

  @override
  Widget build(BuildContext context) {
    final st = AppScope.of(context);
    final sp = st.speciesById(s.species);
    final abilities = {for (final a in sp?.abilities ?? <String>[]) a: st.abilityNames[a] ?? a};
    final moveOpts = {for (final m in _learnset) m: st.moveName(m)};
    final total = s.spTotal;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
        PickField(label: 'Espécie', value: s.species, options: speciesOptions(st), onChanged: (v) {
          s.species = v; final ns = st.speciesById(v); s.ability = ns?.abilities.first ?? ''; s.moves = []; _emit(); _loadLs();
        }),
        SizedBox(width: 170, child: DropdownButtonFormField<String>(
          initialValue: abilities.containsKey(s.ability) ? s.ability : null,
          decoration: const InputDecoration(labelText: 'Habilidade'),
          items: abilities.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(),
          onChanged: (v) { s.ability = v ?? ''; _emit(); },
        )),
        PickField(label: 'Item', value: s.item ?? '', options: st.itemNames, width: 180, onChanged: (v) { s.item = v.isEmpty ? null : v; _emit(); }),
        SizedBox(width: 150, child: DropdownButtonFormField<String>(
          initialValue: st.natureNames.containsKey(s.nature) ? s.nature : null,
          decoration: const InputDecoration(labelText: 'Natureza'),
          items: st.natureNames.entries.map((e) => DropdownMenuItem(value: e.key, child: Text(e.value))).toList(),
          onChanged: (v) { s.nature = v ?? 'serious'; _emit(); },
        )),
      ]),
      const SizedBox(height: SySpace.s12),
      Row(children: [
        Text('Stat Points', style: Theme.of(context).textTheme.bodySmall),
        const SizedBox(width: SySpace.s8),
        Text('$total / ${widget.spMaxTotal}', style: mono(context, color: total > widget.spMaxTotal ? context.sy.dangerText : context.sy.textSecondary)),
      ]),
      const SizedBox(height: SySpace.s4),
      Wrap(spacing: SySpace.s8, children: [
        for (final k in ['hp', 'atk', 'def', 'spa', 'spd', 'spe'])
          SizedBox(width: 72, child: TextFormField(
            key: ValueKey('${s.species}-$k'),
            initialValue: '${s.sp[k] ?? 0}',
            style: mono(context, size: SyType.body),
            decoration: InputDecoration(labelText: k.toUpperCase(), errorText: (s.sp[k] ?? 0) > widget.spMaxStat ? 'máx ${widget.spMaxStat}' : null),
            onChanged: (v) { s.sp[k] = int.tryParse(v) ?? 0; _emit(); },
          )),
      ]),
      const SizedBox(height: SySpace.s12),
      Wrap(spacing: SySpace.s8, runSpacing: SySpace.s8, children: [
        for (var i = 0; i < 4; i++)
          PickField(label: 'Golpe ${i + 1}', value: i < s.moves.length ? s.moves[i] : '', options: moveOpts, width: 180, onChanged: (v) {
            while (s.moves.length <= i) { s.moves.add(''); }
            s.moves[i] = v; _emit();
          }),
      ]),
    ]);
  }
}

String pct(num v) => '${v.toStringAsFixed(0)}%';
String tr(String k) => S.t(k);
