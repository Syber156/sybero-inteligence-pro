# Sybero Inteligence Pro
**Competitive Battle Analytics** para Pokémon Champions — Desenvolvido por Marcelo de Oliveira Lima.

| Edição | Plataforma | Artefato |
|---|---|---|
| Desktop Edition | Windows 10/11 x64 | `SyberoInteligencePro.exe`, `SyberoInteligencePro-Setup.exe`, ZIP portátil |
| Mobile Edition | Android 8.0+ (arm64, armv7, x86_64) | `SyberoInteligencePro.apk` (universal) e APKs por ABI |

Funciona 100% offline: sem login, servidor, assinatura ou IA paga. Motor estratégico algorítmico em Rust compartilhado pelas duas edições.

## Funcionalidades
Batalhas Singles/Doubles com sessões isoladas e recomendações progressivas (melhor ação, alternativa, opção conservadora, dano, chance de KO, riscos, respostas prováveis, confiança) · Calculadoras de dano/velocidade/tipos · Team Builder (7 modos, 10 arquétipos) · Team Optimizer com bloqueios · Avaliação 0–100 documentada · Matriz de cobertura e de matchups · Inventário ilimitado · Meta (importação validada) · Visão (capturas, gravações, OCR do sistema, calibração e correção manual; captura ao vivo só em ambiente autorizado) · Simulador · Treinamento (reanálise de partidas) · Histórico · Backup/transferência PC↔Android por arquivo JSON.

## Dados e limitações
- Dataset de referência: Pokémon Showdown, mod `champions` (MIT), **não verificado oficialmente** — sinalizado na interface.
- Estatísticas de meta não são incluídas: importe datasets de fontes autorizadas (`docs/meta-format.md`).
- Mecânicas não modeladas e metodologia de notas: `SPEC.md`.
- Assistência em partidas reais só onde for expressamente permitida; desabilitada por padrão. Sem leitura de memória, injeção, automação ou interceptação de rede.

## Compilação
Pré-requisitos comuns: Rust estável, Python 3.

```bash
cargo test --workspace
```

Windows (PowerShell, com Flutter, VS Build Tools C++ e Inno Setup 6):
```bash
pwsh ./scripts/build_windows.ps1
```

Android (Android SDK + NDK, JDK 17, cargo-ndk):
```bash
./scripts/build_android.sh
```

Assinatura Android: o APK em `dist/` foi assinado com uma chave local gerada neste ambiente (`apps/android/keystore/`, fora do git). Guarde-a para poder atualizar o app instalado, ou substitua pela sua. Para usar a sua chave, crie `apps/android/key.properties` (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`) ou defina `SYBERO_KEYSTORE*` no CI. Nunca versione chaves.

Atualizar dados de referência:
```bash
npm i pokemon-showdown@0.11.11 && node scripts/import_showdown.cjs ./node_modules champions data/champions/dataset.json
```

Regerar tokens de design e marca (após editar `shared/`):
```bash
python3 scripts/gen_tokens.py
```

## Estrutura
`core/sybero-core` motor · `bindings/ffi` C ABI/JNI · `apps/desktop` Flutter · `apps/android` Kotlin/XML · `shared/` marca, tokens, rulesets, logomarca · `data/` datasets · `scripts/` builds e geradores · `.github/workflows` CI.

Pokémon é marca registrada de seus respectivos detentores. Este software é independente e não afiliado.
