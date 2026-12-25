/* Linux:   cc example.c -I<library>/include -L<library>/linux-x64 -lbangla -Wl,-rpath,<library>/linux-x64
 * macOS:   the same with the folder macos
 * Windows: cl /utf-8 example.c /I<library>\include <library>\windows-x64\bangla.lib
 */
#include <stdio.h>
#include <string.h>

#include "bangla.h"

/* Lines into "a, b, c", leaving out the first `skip` bytes of each. */
static void print_lines(const char *lines, size_t skip) {
    const char *separator = "";
    while (*lines) {
        size_t length = strcspn(lines, "\n");
        printf("%s%.*s", separator, (int)(length - skip), lines + skip);
        separator = ", ";
        lines += length + (lines[length] == '\n');
    }
    printf("\n");
}

int main(void) {
    BanglaEngine *engine = bangla_new();
    if (!engine) return 1;

    char *text = bangla_convert(engine, "ajke khub gorom poreche.");
    printf("%s\n", text);
    bangla_string_free(text);

    char *words = bangla_suggest(engine, "আমি তোমাকে ", "bhalobashi", 3);
    print_lines(words, 1); /* each line begins with its kind */
    bangla_string_free(words);

    char *next = bangla_predict(engine, "আমি তোমাকে ", 3);
    print_lines(next, 0);
    bangla_string_free(next);

    /* The user prefers another spelling. Keep `learned` for the next time. */
    bangla_learn(engine, "", "bhalobashi", "ভালবাসি");
    char *learned = bangla_export_learned(engine);
    bangla_import_learned(engine, learned);
    bangla_string_free(learned);

    words = bangla_suggest(engine, "", "bhalobashi", 1);
    print_lines(words, 1);
    bangla_string_free(words);

    bangla_free(engine);
    return 0;
}
