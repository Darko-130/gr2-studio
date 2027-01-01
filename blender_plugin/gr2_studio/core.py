"""Verbindung zum Rust-Kern: Anfrage hin, Antwort zurück."""

import ctypes
import json
import os
import platform
import struct
import sys

import numpy as np

_library = None


class Gr2Error(Exception):
    """Fehler mit verständlicher deutscher Meldung."""


def _path():
    machine = platform.machine().lower()
    if machine in ("x86_64", "amd64"):
        name = {"linux": "libgr2_core.so", "win32": "gr2_core.dll"}.get(sys.platform)
        if name:
            return os.path.join(os.path.dirname(__file__), "lib", name)
    raise Gr2Error("Für dieses System liegt noch kein Rust-Kern bei (nur Windows und Linux, 64 Bit).")


def library():
    global _library
    if _library is None:
        path = _path()
        if not os.path.exists(path):
            raise Gr2Error("Der Rust-Kern fehlt im Plugin-Ordner. Bitte installiere das Plugin neu.")
        lib = ctypes.CDLL(path)
        lib.gr2_call.argtypes = [
            ctypes.c_char_p,
            ctypes.c_size_t,
            ctypes.POINTER(ctypes.c_void_p),
            ctypes.POINTER(ctypes.c_size_t),
        ]
        lib.gr2_call.restype = ctypes.c_int32
        lib.gr2_free.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        lib.gr2_free.restype = None
        _library = lib
    return _library


class Blob:
    """Sammelt Zahlenreihen für eine Anfrage."""

    def __init__(self):
        self.parts = []
        self.size = 0

    def add(self, array, dtype=np.float32):
        data = np.ascontiguousarray(array, dtype=dtype).tobytes()
        reference = {"at": self.size, "n": len(data) // np.dtype(dtype).itemsize}
        self.parts.append(data)
        self.size += len(data)
        return reference

    def ints(self, array):
        return self.add(array, np.uint32)

    def bytes(self, array):
        return self.add(array, np.uint8)


class Answer:
    def __init__(self, raw):
        length = struct.unpack_from("<I", raw)[0]
        self.info = json.loads(raw[4 : 4 + length].decode("utf-8"))
        self._raw = raw
        self._base = 4 + length

    def array(self, reference):
        kind = np.float32 if reference["t"] == "f" else np.uint32
        return np.frombuffer(self._raw, kind, reference["n"], self._base + reference["at"])


def call(request, blob=None):
    text = json.dumps(request).encode("utf-8")
    data = struct.pack("<I", len(text)) + text + b"".join(blob.parts if blob else ())
    lib = library()
    out, size = ctypes.c_void_p(), ctypes.c_size_t()
    code = lib.gr2_call(data, len(data), ctypes.byref(out), ctypes.byref(size))
    raw = ctypes.string_at(out, size.value)
    lib.gr2_free(out, size)
    if code != 0:
        raise Gr2Error(raw.decode("utf-8", "replace"))
    return Answer(raw)
