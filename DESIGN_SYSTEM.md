# DESIGN SYSTEM — Sybero Inteligence Pro

Fonte única: `shared/design-tokens/tokens.json` + `shared/brand/brand.json` → `scripts/gen_tokens.py` gera `apps/desktop/lib/theme/tokens.g.dart` e `apps/android/app/src/main/res/values*/sy_*.xml`, `brand.xml`.

## Marca
- Nome: **Sybero Inteligence Pro** · Slogan: *Competitive Battle Analytics*.
- Logomarca: "S" geométrico em traço contínuo (Primary) com terminal quadrado (Text Primary) sobre badge Background/Border (`shared/assets/brand/logo.svg`, `logo-mono.svg`, PNGs e `app.ico`). Sem gradientes, neon, robôs ou cérebros.

## Cores (validadas WCAG AA)
| Token | Dark | Light |
|---|---|---|
| background | #0D1117 | #F6F8FA |
| surface | #161B22 | #FFFFFF |
| elevated | #21262D | #EAEFF4 |
| border | #30363D | #D0D7DE |
| primary | #2F81F7 | #0969DA |
| on_primary | #0D1117 | #FFFFFF |
| primary_text (texto sobre elevated) | #58A6FF | #0550AE |
| success | #3FB950 | #1A7F37 |
| warning | #D29922 | #9A6700 |
| danger / danger_text | #F85149 / #FF7B72 | #CF222E / #A40E26 |
| text_primary | #E6EDF3 | #1F2328 |
| text_secondary | #8B949E | #59636E |

Ajustes de contraste: `primary` sobre `elevated` (dark) = 4.06 → usar `primary_text`; rótulo branco sobre primary dark = 3.75 → usar `on_primary`. Em light, success/warning sobre `elevated` ficam <4.5 → usar somente sobre background/surface ou como ícone + texto.

## Tipografia
Desktop: Inter; números/estatísticas JetBrains Mono. Mobile: fonte do sistema; `monospace` para números. Escala: 24 título · 18 seção · 15 subtítulo · 14 corpo · 12 secundário (sp no Android, respeitando escala de fonte).

## Espaço, forma e estados
Espaços 4/8/12/16/24/32 · Raios 4/6/8/12 (cards ≤8) · Borda 1 · Sombras: nenhuma · Toque mínimo 48dp. Estados: foco (anel 2px primary), hover (elevated), ativo, desabilitado (opacidade 0.5), carregando (indicador linear), erro (danger_text + mensagem acionável). Temas: claro, escuro, sistema. Idioma padrão pt-BR, inglês opcional.

## Regras
Densidade equilibrada, tabelas compactas, ícones lineares, sem emojis, sem chatbot como interface, sem animações pesadas, estados vazios úteis, nenhuma estatística fictícia.
