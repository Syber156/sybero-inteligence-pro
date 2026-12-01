# SPEC — Sybero Inteligence Pro (Competitive Battle Analytics)

Edições: **Desktop Edition** (Windows, `SyberoInteligencePro.exe`, `SyberoInteligencePro-Setup.exe`) e **Mobile Edition** (Android, `SyberoInteligencePro.apk`, `com.sybero.inteligencepro`). Motor, regras, modelos e identidade compartilhados; interfaces independentes. Offline, sem login, sem servidor, sem LLM.

## 1. Dados (Champions)
- Dataset versionado com `meta` (fonte, licença, versão, data, regulamento, `validation`). Atual: `showdown-champions-0.11.11`, `reference_unverified`.
- Espécies/formas, tipos, base stats, habilidades, golpes (poder, precisão, prioridade, categoria, alvo, flags, secundários), itens (Mega Stones), naturezas, learnsets, tabela de tipos.
- Rulesets JSON (`shared/rulesets`): formato, bring/pick, nível, sistema de atributos, limites SP, cláusulas, banimentos, Megas por batalha.
- Integridade SHA-256, carga incremental (`data.load`), rollback (`data.reset`). Dados ausentes nunca são inventados.

## 2. Mecânicas implementadas (battle.rs/damage.rs/speed.rs)
Singles e Doubles; trocas; prioridade (+Prankster, Gale Wings, Triage, Grassy Glide); ordem por velocidade com empates aleatórios; Trick Room; Tailwind; paralisia; Choice Scarf/Iron Ball; dano Gen 9 (16 rolagens, pokeRound, STAB/Adaptability, efetividade, crítico 1.5 e estágios, spread 0.75, clima, terreno, telas, queimadura, itens e ~40 habilidades); imunidades por tipo/habilidade/Air Balloon/Psychic Terrain; precisão/evasão; multi-hit (2–5 = 35/35/15/15, Skill Link, Loaded Dice); chance de KO até 4 usos (convolução, precisão, críticos, Sturdy/Focus Sash); Protect e variantes (1/3ⁿ), Wide/Quick Guard, Fake Out, Follow Me/Rage Powder, Lightning Rod/Storm Drain, Helping Hand; status e imunidades (Misty/Electric Terrain); boosts (Contrary, Simple, Clear Body, Defiant, Competitive); Intimidate; climas/terrenos por habilidade/golpe com itens de duração; hazards (Stealth Rock, Spikes, Toxic Spikes, Sticky Web) e remoção; telas/Aurora Veil; drenagem, recuo, Life Orb, Rocky Helmet/Rough Skin; Leftovers/Black Sludge/Grassy Terrain/sand/burn/poison/toxic; U-turn/Volt Switch; Roar/Whirlwind; Mega Evolução (1 por batalha); substituição de derrotados; condição de vitória.
**Não modelados (resultado sinalizado `supported=false` ou ignorado):** golpes de poder variável/OHKO/dano fixo, Substitute, Encore/Taunt/Disable, confusão, Leech Seed, Perish Song, Transform/Illusion, habilidades/itens fora da lista acima, ordem dinâmica intra-turno pós-Tailwind.

## 3. Sessões
ID único, formato, ruleset, versão/SHA do dataset, snapshot imutável do time (SHA-256), observações próprias/adversárias (somente informações reveladas), campo, histórico de turnos, registro de recomendações. Nova partida: arquiva anterior, cancela análises, descarta progresso, nova época. Resultados assíncronos antigos rejeitados (`Stale`/`Cancelled`). Recuperação automática após falha (`session_recoverable`).

## 4. Inteligência
Entrega: melhor ação, segunda alternativa, opção conservadora (maior pior-caso), alvos, dano min–máx %, chance de KO calculada, riscos (revelados vs hipótese), respostas adversárias prováveis, justificativa, confiança separada (`data`, `hidden_info`, `search`, `overall`) e lista de desconhecidos. Campos `heuristic_*` são escala 0–1 de avaliação, **não** probabilidade de vitória. Perfis: Ultra Lite (1 thread, 600 ms, sem rollout), Balanced (2 threads, 1,5 s, rollout 1), Performance (4 threads, 4 s, rollout 2).

## 5. Times
- **Legalidade**: espécie, forma Mega (proibida diretamente), tags banidas, Species/Item Clause, habilidade, item, 1–4 golpes únicos e aprendíveis, natureza, SP por atributo/total.
- **Avaliação 0–100** (pesos): Ofensiva 0.18 (cobertura SE ×60 + ataque médio/200 ×40); Defensiva 0.16 (média por tipo de 50+15·(resist+1.5·imune−fraco), −8 por fraqueza compartilhada); Velocidade 0.12 (50·fração Spe≥120 + 15/controle até 2 + 10/prioridade até 2); Sinergia 0.14 (fraquezas cobertas por parceiros); Flexibilidade 0.10; Consistência 0.10 (precisão média 70→0, 100→100); Resistência ao meta 0.12 (top 12 do meta: resistir STAB + atingir SE; sem meta = 50 e confiança reduzida); Recuperação 0.08. Classes S+ ≥95, S 90–94, A 80–89, B 70–79, C 60–69, D <60.
- **Builder** modos: meta, inventory, required, optimize, acquire, anti_archetype, balanced; arquétipos Balance, HyperOffense, BulkyOffense, Stall, Rain, Sun, Sand, TrickRoom, AntiMeta, Hybrid. Saída: sets completos, funções, leads, ameaças, aquisições, problemas de legalidade.
- **Optimizer**: propostas de substituição com bloqueios (espécie, golpes, item, habilidade, SP, função), comparação antes/depois, nunca aplica sem confirmação. Versões, duplicação e restauração no banco.
- **Matchups**: dano máximo causado/recebido por par e vantagem de velocidade.

## 6. Meta
Importação manual/fonte autorizada (`meta.import`), validada contra dataset; separada por formato/regulamento/período; persistida; `meta.top` informa ausência quando não há dados. Nenhuma estatística é gerada pelo app.

## 7. Persistência e privacidade
SQLite local (inventário, recursos, times versionados, sessões, histórico, configurações, meta). Backup JSON versionado com importação atômica. Exclusão de histórico/sessões. Sem telemetria; nada enviado a serviços externos.

## 8. Conformidade
Análise em tempo real desabilitada por padrão; disponível apenas quando o usuário declara ambiente autorizado. Funções principais: replays, capturas, treino, simulação. Proibido: leitura de memória, injeção, modificação de arquivos do jogo, interceptação de rede, automação de comandos, bots, evasão de anticheat, ocultação de processos.

## 8b. Visão computacional (Fase 8)
- **Motor (`vision.rs`)**: frames RGBA processados um por vez; dHash/aHash; detector de mudança (grade 64×36, máximo por bloco, robusto a ruído de compressão) que descarta frames repetidos; leitura de barra de HP por classificação HSV com tolerância a lacunas, coerência cor×percentual e confiança; HP 0% sempre exige confirmação; biblioteca de templates aprendida a partir de correções do usuário (nenhum sprite proprietário é embutido); suavização por mediana em sequências.
- **Layouts**: regiões normalizadas (`oppN/meN.hp|sprite|name`, `text`, `field.weather`) com proporção de calibração; modelo inicial explicitamente `uncalibrated`; leituras de layouts não calibrados ou com proporção divergente têm confiança reduzida.
- **Texto**: OCR pela plataforma (Windows.Media.Ocr; ML Kit via Play Services) → correspondência aproximada (Levenshtein) contra o dataset e tabela de traduções importável → interpretação por padrões de frases (`shared/vision/text_patterns_en.json`, série principal, `unverified` para o Champions, editáveis).
- **Aplicação**: `vision.apply` só aplica leituras com confiança ≥ 0,75 ou corrigidas; o restante volta como pendência para confirmação manual.
- **Fontes**: imagem avulsa, pasta de frames, vídeo (Desktop: ffmpeg do usuário, opcional; Android: MediaMetadataRetriever, 1 fps), pasta monitorada por eventos do sistema (Desktop) e MediaProjection (Android) — as duas últimas apenas com assistência ao vivo habilitada (verificado também no motor).
- **Limitações**: coordenadas da interface do Champions não são fornecidas (calibração obrigatória); frases em PT-BR não incluídas; sem OCR no Linux.

## 8c. Replay Intelligence e Treinamento (Fase 9)
- Registro estruturado por turno (`TurnRecord.my_choices`: golpe/alvo/Mega ou troca por slot) e **snapshot das observações no momento da decisão** (`Session.snapshots`), gravado antes de aplicar HP/campo do turno.
- Revisão (`replay.review`): para cada turno, determiniza apenas o que era conhecido (`replay::session_at`), avalia todas as ações conjuntas (a escolhida nunca é podada), calcula posição, arrependimento heurístico (melhor − escolhida) e marca decisão crítica (≥ 0,04). Inclui análise de leads (matriz de matchups contra o preview), trocas e condições de vitória no último estado.
- Treinamento (`replay.turns`, `training.grade`): cenários reconstruídos por turno; o jogador escolhe uma jogada e recebe posição/arrependimento e alternativas.
- Estatísticas pessoais (`history.personal`): por formato, time, Pokémon próprio, adversário, desmaios, tendência recente; recomendações personalizadas com amostra mínima, mantidas separadas do estado factual (tabela `reviews`).

## 9. API (métodos)
`app.info, data.load/reset/species_search/species/move/moves/items/abilities/natures/rulesets, calc.stats/damage/damage_compare/speed/speed_range/types, team.validate/types/evaluate/matchups/build/replace/save/list/get/versions/restore/duplicate/delete, inventory.upsert/list/delete/duplicates/import, resources.set/list, session.start/get/update/recommend/progress/cancel/finish/load, history.list/stats/delete_all, settings.get/set, backup.export/import, meta.import/list/top, analysis.snapshot, sim.battle, vision.layouts.list/layout.template/layout.save/layout.delete/analyze/sequence/sequence.reset/learn/library.stats/library.clear/match_name/parse_text/patterns.get/patterns.set/translations.import/apply`. Replay/treino: `replay.turns/review`, `training.grade`, `history.personal`. Nativos: `sybero_vision_image` (C), `NativeCore.analyzeImage/analyzeRgba` (JNI).
