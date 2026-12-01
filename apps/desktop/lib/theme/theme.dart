// Tema Material derivado dos tokens compartilhados.
// Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import 'tokens.g.dart';

extension SyThemeX on BuildContext {
  SyColors get sy => Theme.of(this).brightness == Brightness.dark ? SyColors.dark : SyColors.light;
}

ThemeData buildTheme(SyColors c) {
  final base = c.isDark ? ThemeData.dark(useMaterial3: true) : ThemeData.light(useMaterial3: true);
  final scheme = ColorScheme(
    brightness: c.isDark ? Brightness.dark : Brightness.light,
    primary: c.primary, onPrimary: c.onPrimary, secondary: c.primary, onSecondary: c.onPrimary,
    error: c.danger, onError: c.onPrimary, surface: c.surface, onSurface: c.textPrimary,
    surfaceContainerHighest: c.elevated, outline: c.border, outlineVariant: c.border,
  );
  final text = base.textTheme.apply(fontFamily: SyType.font, bodyColor: c.textPrimary, displayColor: c.textPrimary).copyWith(
    titleLarge: TextStyle(fontFamily: SyType.font, fontSize: SyType.title, fontWeight: FontWeight.w600, color: c.textPrimary),
    headlineSmall: TextStyle(fontFamily: SyType.font, fontSize: SyType.section, fontWeight: FontWeight.w600, color: c.textPrimary),
    // titleMedium é usado por campos/dropdowns: mantém tamanho de corpo.
    titleMedium: TextStyle(fontFamily: SyType.font, fontSize: SyType.body, color: c.textPrimary),
    titleSmall: TextStyle(fontFamily: SyType.font, fontSize: SyType.subtitle, fontWeight: FontWeight.w600, color: c.textPrimary),
    bodyLarge: TextStyle(fontFamily: SyType.font, fontSize: SyType.body, color: c.textPrimary),
    bodyMedium: TextStyle(fontFamily: SyType.font, fontSize: SyType.body, color: c.textPrimary),
    bodySmall: TextStyle(fontFamily: SyType.font, fontSize: SyType.secondary, color: c.textSecondary),
    labelLarge: const TextStyle(fontFamily: SyType.font, fontSize: SyType.body, fontWeight: FontWeight.w600),
  );
  const r = BorderRadius.all(Radius.circular(SyRadius.sm));
  final border = OutlineInputBorder(borderRadius: r, borderSide: BorderSide(color: c.border));
  return base.copyWith(
    colorScheme: scheme,
    scaffoldBackgroundColor: c.background,
    canvasColor: c.surface,
    dividerColor: c.border,
    textTheme: text,
    splashFactory: NoSplash.splashFactory,
    visualDensity: VisualDensity.compact,
    cardTheme: CardThemeData(color: c.surface, elevation: 0, margin: EdgeInsets.zero, shape: RoundedRectangleBorder(borderRadius: const BorderRadius.all(Radius.circular(SyRadius.md)), side: BorderSide(color: c.border))),
    inputDecorationTheme: InputDecorationTheme(isDense: true, filled: true, fillColor: c.background, border: border, enabledBorder: border,
      focusedBorder: OutlineInputBorder(borderRadius: r, borderSide: BorderSide(color: c.primary, width: 2)),
      contentPadding: const EdgeInsets.symmetric(horizontal: SySpace.s12, vertical: SySpace.s8), labelStyle: TextStyle(color: c.textSecondary)),
    filledButtonTheme: FilledButtonThemeData(style: FilledButton.styleFrom(backgroundColor: c.primary, foregroundColor: c.onPrimary, shape: const RoundedRectangleBorder(borderRadius: r), minimumSize: const Size(0, 36))),
    outlinedButtonTheme: OutlinedButtonThemeData(style: OutlinedButton.styleFrom(foregroundColor: c.textPrimary, side: BorderSide(color: c.border), shape: const RoundedRectangleBorder(borderRadius: r), minimumSize: const Size(0, 36))),
    textButtonTheme: TextButtonThemeData(style: TextButton.styleFrom(foregroundColor: c.primaryText, shape: const RoundedRectangleBorder(borderRadius: r))),
    dialogTheme: DialogThemeData(backgroundColor: c.surface, shape: RoundedRectangleBorder(borderRadius: const BorderRadius.all(Radius.circular(SyRadius.md)), side: BorderSide(color: c.border))),
    tooltipTheme: TooltipThemeData(decoration: BoxDecoration(color: c.elevated, border: Border.all(color: c.border), borderRadius: const BorderRadius.all(Radius.circular(SyRadius.xs))), textStyle: TextStyle(color: c.textPrimary, fontSize: SyType.secondary)),
    dataTableTheme: DataTableThemeData(headingTextStyle: TextStyle(color: c.textSecondary, fontSize: SyType.secondary, fontWeight: FontWeight.w600), dataRowMinHeight: 32, dataRowMaxHeight: 40, headingRowHeight: 32, dividerThickness: 1),
    focusColor: c.primary.withValues(alpha: 0.2),
    hoverColor: c.elevated,
  );
}

TextStyle mono(BuildContext ctx, {double? size, Color? color, FontWeight? weight}) =>
    TextStyle(fontFamily: SyType.mono, fontSize: size ?? SyType.secondary, color: color ?? ctx.sy.textPrimary, fontWeight: weight);
