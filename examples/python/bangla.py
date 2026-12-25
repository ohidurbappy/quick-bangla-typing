"""Bangla for Python, through the C library. Needs nothing but Python 3.

    from bangla import Bangla
    bangla = Bangla("path/to/bangla.dll")  # libbangla.so, libbangla.dylib
    bangla.convert("ami tomake bhalobashi")

Try it: python bangla.py path/to/the/library
"""

import ctypes
import os
import sys
from ctypes import c_char_p, c_size_t, c_void_p

KINDS = {"m": "match", "c": "completion", "l": "literal"}

# Strings from the library are c_void_p, because ctypes would turn a c_char_p
# into bytes and lose the pointer that has to be released.
SIGNATURES = {
    "bangla_new": (c_void_p, []),
    "bangla_free": (None, [c_void_p]),
    "bangla_string_free": (None, [c_void_p]),
    "bangla_convert": (c_void_p, [c_void_p, c_char_p]),
    "bangla_suggest": (c_void_p, [c_void_p, c_char_p, c_char_p, c_size_t]),
    "bangla_predict": (c_void_p, [c_void_p, c_char_p, c_size_t]),
    "bangla_learn": (None, [c_void_p, c_char_p, c_char_p, c_char_p]),
    "bangla_forget": (None, [c_void_p, c_char_p]),
    "bangla_export_learned": (c_void_p, [c_void_p]),
    "bangla_import_learned": (None, [c_void_p, c_char_p]),
}


class Bangla:
    def __init__(self, library):
        self._lib = ctypes.CDLL(os.path.abspath(library))
        for name, (result, arguments) in SIGNATURES.items():
            function = getattr(self._lib, name)
            function.restype, function.argtypes = result, arguments
        self._engine = self._lib.bangla_new()
        if not self._engine:
            raise RuntimeError("the Bangla engine did not start")

    def __del__(self):
        if getattr(self, "_engine", None):
            self._lib.bangla_free(self._engine)

    def convert(self, text):
        """Whole text at once, taking the best word every time."""
        return self._take(self._lib.bangla_convert(self._engine, text.encode()))

    def suggest(self, before, typed, most=7):
        """Candidates for one roman word as (word, kind), best first."""
        found = self._lib.bangla_suggest(self._engine, before.encode(), typed.encode(), most)
        return [(line[1:], KINDS[line[0]]) for line in self._take(found).splitlines()]

    def predict(self, before, most=5):
        """Likely next words."""
        return self._take(self._lib.bangla_predict(self._engine, before.encode(), most)).splitlines()

    def learn(self, before, typed, word):
        """Remember that `word` was chosen for `typed` after `before`."""
        self._lib.bangla_learn(self._engine, before.encode(), typed.encode(), word.encode())

    def forget(self, word):
        self._lib.bangla_forget(self._engine, word.encode())

    @property
    def learned(self):
        """What has been learned, as text to store and to set again."""
        return self._take(self._lib.bangla_export_learned(self._engine))

    @learned.setter
    def learned(self, data):
        self._lib.bangla_import_learned(self._engine, data.encode())

    def _take(self, pointer):
        try:
            return ctypes.string_at(pointer).decode()
        finally:
            self._lib.bangla_string_free(pointer)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    bangla = Bangla(sys.argv[1])

    print(bangla.convert("ajke khub gorom poreche."))
    print(", ".join(word for word, kind in bangla.suggest("আমি তোমাকে ", "bhalobashi", 3)))
    print(", ".join(bangla.predict("আমি তোমাকে ", 3)))

    # The user prefers another spelling. Keep `learned` for the next time.
    bangla.learn("", "bhalobashi", "ভালবাসি")
    bangla.learned = bangla.learned
    print(bangla.suggest("", "bhalobashi", 1)[0][0])
