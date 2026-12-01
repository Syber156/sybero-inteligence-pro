// Ponte FFI com o motor Rust (lib sybero_native). Chamadas pesadas rodam em isolates.
// Desenvolvido por Marcelo de Oliveira Lima
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'package:ffi/ffi.dart';

typedef _CallC = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _VoidC = Void Function();
typedef _VoidD = void Function();
typedef _FreeC = Void Function(Pointer<Utf8>);
typedef _FreeD = void Function(Pointer<Utf8>);

class NativeError implements Exception {
  final String message;
  NativeError(this.message);
  @override
  String toString() => message;
}

class _Lib {
  final DynamicLibrary lib;
  late final _CallC init = lib.lookupFunction<_CallC, _CallC>('sybero_init');
  late final _CallC call = lib.lookupFunction<_CallC, _CallC>('sybero_call');
  late final _VoidD cancel = lib.lookupFunction<_VoidC, _VoidD>('sybero_cancel');
  late final _FreeD free = lib.lookupFunction<_FreeC, _FreeD>('sybero_free');
  _Lib(this.lib);

  static _Lib open() {
    final override = Platform.environment['SYBERO_NATIVE_LIB'];
    if (override != null) return _Lib(DynamicLibrary.open(override));
    final name = Platform.isWindows ? 'sybero_native.dll' : Platform.isMacOS ? 'libsybero_native.dylib' : 'libsybero_native.so';
    final exeDir = File(Platform.resolvedExecutable).parent.path;
    for (final p in ['$exeDir${Platform.pathSeparator}$name', '$exeDir/lib/$name', name]) {
      try { return _Lib(DynamicLibrary.open(p)); } catch (_) {}
    }
    throw NativeError('Biblioteca nativa $name não encontrada');
  }

  String invoke(_CallC f, String arg) {
    final a = arg.toNativeUtf8();
    try {
      final r = f(a);
      final s = r.toDartString();
      free(r);
      return s;
    } finally {
      malloc.free(a);
    }
  }
}

String _rawCall(String req) {
  final l = _Lib.open();
  return l.invoke(l.call, req);
}

/// Cliente do motor. `call` roda em isolate separado; `cancel` é síncrono e thread-safe.
class Native {
  static _Lib? _lib;

  static Future<void> init(String dbPath) async {
    _lib = _Lib.open();
    final r = jsonDecode(_lib!.invoke(_lib!.init, dbPath)) as Map<String, dynamic>;
    if (r['ok'] != true) throw NativeError(r['error']?.toString() ?? 'falha ao iniciar motor');
  }

  static bool get ready => _lib != null;

  static Future<dynamic> call(String method, [Map<String, dynamic> params = const {}]) async {
    if (_lib == null) throw NativeError('motor não inicializado');
    final req = jsonEncode({'method': method, 'params': params});
    final raw = await Isolate.run(() => _rawCall(req));
    final r = jsonDecode(raw) as Map<String, dynamic>;
    if (r['ok'] != true) throw NativeError(r['error']?.toString() ?? 'erro');
    return r['result'];
  }

  /// Chamada síncrona para operações curtas (busca, validação).
  static dynamic callSync(String method, [Map<String, dynamic> params = const {}]) {
    if (_lib == null) throw NativeError('motor não inicializado');
    final r = jsonDecode(_lib!.invoke(_lib!.call, jsonEncode({'method': method, 'params': params}))) as Map<String, dynamic>;
    if (r['ok'] != true) throw NativeError(r['error']?.toString() ?? 'erro');
    return r['result'];
  }

  static void cancel() => _lib?.cancel();
}
