# STATE — Sybero Inteligence Pro
Atualizado: 2026-12-01 · Fases 1–8 implementadas; 9 parcial; 10 parcial.

## Concluído e validado
| Área | Arquivos | Validação |
|---|---|---|
| Dados Champions (Showdown `champions` MIT, npm 0.11.11): 347 espécies, 500 golpes, 148 itens, 316 habilidades, learnsets, tipos | `scripts/import_showdown.cjs`, `data/champions/dataset.json`, `data.rs` | testes de carga, SHA-256, fórmula SP |
| Rulesets Singles/Doubles (Flat Rules, SP 66/32, nível 50, 1 Mega) | `shared/rulesets/*.json` | testes |
| Damage/Speed/Type engines | `damage.rs`, `speed.rs`, `model.rs` | caso conferido à mão (206–246), propriedades, imunidades, spread, clima, telas, KO |
| Battle engine Singles/Doubles | `battle.rs` | turno/KO, Protect, Fake Out, Tailwind, Trick Room, Mega, status/residual |
| Sessões isoladas + recuperação | `session.rs`, `db.rs` | troca time/formato, resultados atrasados, concorrência, crash |
| Hipóteses ocultas + IA progressiva | `belief.rs`, `ai.rs` | escolha de KO, cancelamento, ações conjuntas; bench release: 1º resultado 7 ms, 15k sim/158 ms (x86) |
| Times: legalidade, nota 0–100, builder, optimizer, matchups | `team.rs` | testes |
| Meta (importação validada, separação) | `meta.rs`, `docs/meta-format.md` | testes |
| SQLite (migrations v2, inventário, times versionados, histórico, backup atômico) | `db.rs` | testes |
| API JSON + FFI C + JNI | `api.rs`, `bindings/ffi` | e2e API, C ABI; build `--features jni` (host) |
| Marca/tokens centralizados, logomarca, ícones | `shared/brand`, `shared/design-tokens`, `scripts/gen_tokens.py`, `scripts/render_icons.cjs` | contraste WCAG calculado |
| Desktop Edition (Flutter): 11 telas, FFI em isolates, atalhos, menu recolhível, status | `apps/desktop` | `flutter analyze` limpo, `flutter test` 4/4, build Linux release executado em Xvfb com análise real ponta a ponta |
| Mobile Edition (Kotlin/XML): Início/Batalha/Times/Mais, Inventário, Dano, Meta, Histórico, Config., perfis adaptativos, backup SAF | `apps/android` | **não compilado aqui** (ver bloqueios) |
| Visão: motor (HP, hashes, mudança, templates, texto, patch de sessão) + API + FFI/JNI | `vision.rs`, `api_vision.rs`, `shared/vision/` | 8 testes (fixtures sintéticas); falso positivo "HP 0% com 100%" encontrado no teste de UI e corrigido |
| Visão Desktop: importação, calibração por arraste, correção/ensino, pasta de frames, vídeo (ffmpeg), pasta monitorada, OCR Windows | `apps/desktop/lib/screens/vision.dart`, `windows/runner/ocr_channel.*` | Linux: análise real em Xvfb (62,2% para barra 62%); OCR C++ só compila no CI |
| Visão Android: imagem (SAF), gravação (MediaMetadataRetriever), OCR ML Kit, captura MediaProjection em FGS com bloqueio de conformidade e de aparelho fraco | `VisionScreen.kt`, `CaptureService.kt` | sintaxe Kotlin verificada com compilador do Gradle; sem SDK para compilar |
| CI (motor, Windows+instalador, Android+APK, release por tag) | `.github/workflows/ci.yml`, `scripts/build_*`, `apps/desktop/installer/*.iss` | não executado aqui |

Testes: `cargo test --workspace` → 49 ok (+1 benchmark `--ignored`); clippy `-D warnings` limpo; fmt aplicado.

## Bloqueios reais
- Android SDK/NDK: `dl.google.com` bloqueado neste ambiente → APK e cross-compile JNI só no CI (`android` job). Código Kotlin não compilado localmente.
- Windows: sem runner Windows aqui → `.exe`/instalador só no CI (`desktop-windows`).
- Metas de APK <40 MB / RAM <100 MB não medidas (estimativa: lib nativa ~5 MB/ABI; dataset embutido 0,8 MB).

## Pendências (prioridade)
1. Rodar CI e corrigir eventuais erros de compilação Android/Windows.
2. Fase 8 — validar com capturas reais do Champions (calibrar layout de referência do usuário; medir precisão de HP/sprites/OCR) e adicionar frases PT-BR quando confirmadas no jogo.
3. Mecânicas faltantes (SPEC §2): Substitute, Encore/Taunt, confusão, golpes de poder variável, ordem dinâmica pós-Tailwind.
4. Fase 9: comparação ação realizada × alternativas por turno (registro estruturado de ações), estatísticas por Pokémon.
5. Fase 10: benchmarks em aparelho de 2 GB, auditoria de licenças (`cargo deny`), tela de edição de recursos do inventário.

## Próxima tarefa
Executar o workflow CI no GitHub e estabilizar builds Android/Windows (incluindo OCR C++/WinRT e ML Kit); depois Fase 9 (comparação ação realizada × alternativas por turno).
