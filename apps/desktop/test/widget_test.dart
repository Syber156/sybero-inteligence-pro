// Testes de interface (sem motor nativo). Desenvolvido por Marcelo de Oliveira Lima
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sybero_inteligence_pro/core/app_state.dart';
import 'package:sybero_inteligence_pro/main.dart';
import 'package:sybero_inteligence_pro/theme/tokens.g.dart';
import 'package:sybero_inteligence_pro/widgets/common.dart';

void main() {
  testWidgets('tela de erro fatal exibe orientação', (t) async {
    await t.pumpWidget(AppScope(state: AppState(), child: const SyberoApp(fatal: 'teste')));
    expect(find.text('Não foi possível iniciar o motor'), findsOneWidget);
  });
  test('marca centralizada', () {
    expect(SyBrand.name, 'Sybero Inteligence Pro');
    expect(SyBrand.windowsExecutable, 'SyberoInteligencePro.exe');
  });
  test('PSet serializa', () {
    final s = PSet(species: 'garchomp', moves: ['earthquake', '']);
    expect(s.toJson()['moves'], ['earthquake']);
    expect(PSet.fromJson(s.toJson()).species, 'garchomp');
  });
  testWidgets('componentes básicos', (t) async {
    await t.pumpWidget(const MaterialApp(home: Scaffold(body: Column(children: [EmptyState('vazio'), Meter(0.5), TypeBadge('Fire')]))));
    expect(find.text('vazio'), findsOneWidget);
  });
}
