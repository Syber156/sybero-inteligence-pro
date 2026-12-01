# ARCHITECTURE — Sybero Inteligence Pro

## Camadas
| Camada | Tecnologia | Local |
|---|---|---|
| Motor | Rust 2021 (crate `sybero-core`) | `core/sybero-core` |
| Bindings | C ABI (`sybero_init/call/cancel/free`) + JNI (feature `jni`) — lib `sybero_native` | `bindings/ffi` |
| Desktop | Flutter Desktop (Windows) + `dart:ffi` | `apps/desktop` |
| Android | Kotlin + XML Views, JNI | `apps/android` |
| Persistência | SQLite (rusqlite bundled), WAL, migrations por `PRAGMA user_version` | `db.rs` |
| Tokens/marca | JSON → gerador Python → Dart/XML | `shared/`, `scripts/gen_tokens.py` |

## Decisões
1. **Um crate de motor com módulos** (`data, damage, speed, battle, belief, ai, session, team, meta, db, api`) em vez de 9 crates: menos overhead de build/linking, mesma separação lógica. Pastas `core/*-engine` do plano original foram consolidadas.
2. **Contrato JSON único** (`api.rs`): uma função `call(json)->json` serve FFI e JNI; elimina duplicação de bindings por método. Custo de serialização é desprezível frente às simulações.
3. **Dataset embutido** (`include_bytes!`) para funcionamento offline imediato; `data.load` substitui por arquivo atualizado com verificação SHA-256; `data.reset` faz rollback.
4. **Fonte de dados**: Pokémon Showdown mod `champions` (MIT), via pacote npm versionado. PokéAPI/Smogon não são tratados como compatíveis. Diferenças do Champions codificadas: fórmula de atributos por Stat Points (66 total, 32/atributo, nível 50: HP = base+SP+75; demais = ⌊(base+SP+20)×natureza⌋), paralisia 1/8, sono 2–3 turnos, congelamento ≤3 turnos.
5. **IA algorítmica** (sem LLM): determinização de informação oculta + Monte Carlo de 1 turno com rollouts gulosos opcionais, matriz de payoff ações×respostas, score robusto `0.7·esperado + 0.3·pior caso`, oponente modelado por softmax. Paralelismo com `std::thread::scope`; cancelamento por `AtomicBool`; resultados progressivos em potências de 2 de rodadas.
6. **Isolamento de sessão**: `SessionManager` com época monotônica e token de cancelamento por sessão; `Ticket` rejeita resultados obsoletos; snapshot do time com SHA-256.
7. **Team Builder**: busca em feixe + busca local (hill climbing) sobre pool pré-filtrado (60 candidatos) para evitar explosão combinatória; avaliação por 8 dimensões documentadas.
8. **Visão computacional**: processamento de imagem em Rust puro (crate `image` só com PNG/JPEG); OCR delegado às APIs oficiais das plataformas (Windows.Media.Ocr via canal C++/WinRT no runner; ML Kit não empacotado no APK) em vez de OCR próprio, por precisão e tamanho. Reconhecimento de sprites por templates aprendidos com o usuário (sem distribuir assets proprietários). Captura: Android MediaProjection em serviço de primeiro plano com consentimento; Windows usa ferramentas oficiais de captura do sistema + pasta monitorada por eventos (sem hooks de captura próprios). Conformidade aplicada na UI e no motor (`live_assist_authorized`).

## Fluxo de recomendação
`session.update` (observações) → `session.recommend` → `belief::determinize` (N mundos) → `ai::recommend` (progressivo) → `SessionManager::apply(ticket)` → persistência.
