// Textos da interface (pt-BR padrão, inglês opcional).
// Desenvolvido por Marcelo de Oliveira Lima
const Map<String, Map<String, String>> _s = {
  'nav.overview': {'pt': 'Visão geral', 'en': 'Overview'},
  'nav.battle': {'pt': 'Batalhas', 'en': 'Battles'},
  'nav.builder': {'pt': 'Team Builder', 'en': 'Team Builder'},
  'nav.teams': {'pt': 'Meus times', 'en': 'My teams'},
  'nav.inventory': {'pt': 'Inventário', 'en': 'Inventory'},
  'nav.meta': {'pt': 'Meta atual', 'en': 'Current meta'},
  'nav.calc': {'pt': 'Calculadoras', 'en': 'Calculators'},
  'nav.sim': {'pt': 'Simulador', 'en': 'Simulator'},
  'nav.training': {'pt': 'Treinamento', 'en': 'Training'},
  'nav.history': {'pt': 'Histórico', 'en': 'History'},
  'nav.vision': {'pt': 'Visão', 'en': 'Vision'},
  'nav.settings': {'pt': 'Configurações', 'en': 'Settings'},
  'common.save': {'pt': 'Salvar', 'en': 'Save'},
  'common.cancel': {'pt': 'Cancelar', 'en': 'Cancel'},
  'common.delete': {'pt': 'Excluir', 'en': 'Delete'},
  'common.add': {'pt': 'Adicionar', 'en': 'Add'},
  'common.edit': {'pt': 'Editar', 'en': 'Edit'},
  'common.search': {'pt': 'Pesquisar', 'en': 'Search'},
  'common.import': {'pt': 'Importar', 'en': 'Import'},
  'common.export': {'pt': 'Exportar', 'en': 'Export'},
  'common.empty': {'pt': 'Nada por aqui ainda.', 'en': 'Nothing here yet.'},
  'status.ready': {'pt': 'Pronto', 'en': 'Ready'},
  'status.offline': {'pt': 'Offline · dados locais', 'en': 'Offline · local data'},
  'data.unverified': {'pt': 'Dados de referência não verificados oficialmente para Pokémon Champions', 'en': 'Reference data not officially verified for Pokémon Champions'},
  'battle.recommend': {'pt': 'Analisar', 'en': 'Analyze'},
  'battle.best': {'pt': 'Melhor ação estimada', 'en': 'Best estimated action'},
  'battle.second': {'pt': 'Alternativa', 'en': 'Alternative'},
  'battle.conservative': {'pt': 'Opção conservadora', 'en': 'Conservative option'},
  'battle.risks': {'pt': 'Riscos', 'en': 'Risks'},
  'battle.responses': {'pt': 'Respostas adversárias prováveis', 'en': 'Likely opponent responses'},
  'battle.confidence': {'pt': 'Confiança', 'en': 'Confidence'},
  'battle.disclaimer': {'pt': 'Estimativa por simulação e hipóteses. Não garante a melhor jogada.', 'en': 'Simulation-based estimate. Not a guarantee.'},
  'compliance.live': {'pt': 'Assistência durante partidas reais só deve ser usada onde for expressamente permitida pelas regras vigentes.', 'en': 'Live-match assistance must only be used where expressly allowed by current rules.'},
};

class S {
  static String lang = 'pt';
  static String t(String key) => _s[key]?[lang] ?? _s[key]?['pt'] ?? key;
}
