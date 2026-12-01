#!/usr/bin/env python3
"""Gera tokens de design e marca para Desktop (Dart) e Android (XML) a partir de shared/.
Desenvolvido por Marcelo de Oliveira Lima
"""
import json, os
R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
t = json.load(open(os.path.join(R, 'shared/design-tokens/tokens.json')))
b = json.load(open(os.path.join(R, 'shared/brand/brand.json')))
HDR = '// GERADO por scripts/gen_tokens.py — não editar.\n// Desenvolvido por Marcelo de Oliveira Lima\n'

def camel(k): p = k.split('_'); return p[0] + ''.join(x.title() for x in p[1:])

# Dart
d = [HDR, "import 'package:flutter/material.dart';\n", "class SyColors {", "  final bool isDark;"]
keys = list(t['color']['dark'].keys())
d.append('  final Color ' + ', '.join(camel(k) for k in keys) + ';')
d.append('  const SyColors({required this.isDark, ' + ', '.join(f'required this.{camel(k)}' for k in keys) + '});')
for mode in ('dark', 'light'):
    vals = ', '.join(f"{camel(k)}: Color(0xFF{v[1:]})" for k, v in t['color'][mode].items())
    d.append(f'  static const {mode} = SyColors(isDark: {str(mode == "dark").lower()}, {vals});')
d.append('}\n')
d.append('class SySpace {' + ''.join(f' static const double s{v} = {v};' for v in t['space']) + ' }')
d.append('class SyRadius {' + ''.join(f' static const double {k} = {v};' for k, v in t['radius'].items()) + ' }')
d.append('class SyType {' + ''.join(f' static const double {k} = {v};' for k, v in t['type_scale'].items()) + f" static const String font = '{t['font']['desktop']}'; static const String mono = '{t['font']['desktop_mono']}'; }}")
d.append('class SyBrand {' + ''.join(f" static const String {camel(k)} = '{v}';" for k, v in b.items()) + ' }\n')
p = os.path.join(R, 'apps/desktop/lib/theme/tokens.g.dart'); os.makedirs(os.path.dirname(p), exist_ok=True)
open(p, 'w').write('\n'.join(d))

# Android
def xml_colors(mode):
    rows = ''.join(f'    <color name="sy_{k}">{v}</color>\n' for k, v in t['color'][mode].items())
    return f'<?xml version="1.0" encoding="utf-8"?>\n<!-- GERADO por scripts/gen_tokens.py — não editar. Desenvolvido por Marcelo de Oliveira Lima -->\n<resources>\n{rows}</resources>\n'
res = os.path.join(R, 'apps/android/app/src/main/res')
for folder, mode in (('values', 'light'), ('values-night', 'dark')):
    os.makedirs(os.path.join(res, folder), exist_ok=True)
    open(os.path.join(res, folder, 'sy_colors.xml'), 'w').write(xml_colors(mode))
dims = ''.join(f'    <dimen name="sy_space_{v}">{v}dp</dimen>\n' for v in t['space'])
dims += ''.join(f'    <dimen name="sy_radius_{k}">{v}dp</dimen>\n' for k, v in t['radius'].items())
dims += ''.join(f'    <dimen name="sy_text_{k}">{v}sp</dimen>\n' for k, v in t['type_scale'].items())
dims += f'    <dimen name="sy_touch">{t["touch_target_dp"]}dp</dimen>\n    <dimen name="sy_border">{t["border_width"]}dp</dimen>\n'
open(os.path.join(res, 'values', 'sy_dimens.xml'), 'w').write(f'<?xml version="1.0" encoding="utf-8"?>\n<!-- GERADO por scripts/gen_tokens.py -->\n<resources>\n{dims}</resources>\n')
brand = ''.join(f'    <string name="brand_{k}" translatable="false">{v}</string>\n' for k, v in b.items())
open(os.path.join(res, 'values', 'brand.xml'), 'w').write(f'<?xml version="1.0" encoding="utf-8"?>\n<!-- GERADO por scripts/gen_tokens.py -->\n<resources>\n{brand}</resources>\n')
print('tokens gerados')
