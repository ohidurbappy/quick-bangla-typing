// Bangla for Java 22 and later, through the C library.
//
// Try it: java --enable-native-access=ALL-UNNAMED Bangla.java path/to/the/library

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.io.PrintStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemoryLayout;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.List;
import java.util.stream.Collectors;

/** Safe to use from several threads. */
public final class Bangla implements AutoCloseable {
    /** Kind is 'm' for a match, 'c' for a longer word, 'l' for the exact spelling of the fixed scheme. */
    public record Suggestion(char kind, String word) {}

    private final Arena arena = Arena.ofShared();
    private final SymbolLookup library;
    private final MethodHandle free, stringFree, convert, suggest, predict, learn, exportLearned, importLearned;
    private final MemorySegment engine;

    public Bangla(Path path) {
        library = SymbolLookup.libraryLookup(path.toAbsolutePath(), arena);
        free = function("bangla_free", null, ADDRESS);
        stringFree = function("bangla_string_free", null, ADDRESS);
        convert = function("bangla_convert", ADDRESS, ADDRESS, ADDRESS);
        suggest = function("bangla_suggest", ADDRESS, ADDRESS, ADDRESS, ADDRESS, JAVA_LONG);
        predict = function("bangla_predict", ADDRESS, ADDRESS, ADDRESS, JAVA_LONG);
        learn = function("bangla_learn", null, ADDRESS, ADDRESS, ADDRESS, ADDRESS);
        exportLearned = function("bangla_export_learned", ADDRESS, ADDRESS);
        importLearned = function("bangla_import_learned", null, ADDRESS, ADDRESS);
        engine = (MemorySegment) call(function("bangla_new", ADDRESS));
        if (engine.address() == 0) throw new IllegalStateException("the Bangla engine did not start");
    }

    /** Whole text at once, taking the best word every time. */
    public String convert(String text) {
        return take(call(convert, engine, text));
    }

    /** Candidates for one roman word, best first. */
    public List<Suggestion> suggest(String before, String typed, int most) {
        return take(call(suggest, engine, before, typed, (long) most)).lines()
                .map(line -> new Suggestion(line.charAt(0), line.substring(1))).toList();
    }

    /** Likely next words. */
    public List<String> predict(String before, int most) {
        return take(call(predict, engine, before, (long) most)).lines().toList();
    }

    /** Remember that {@code word} was chosen for {@code typed} after {@code before}. */
    public void learn(String before, String typed, String word) {
        call(learn, engine, before, typed, word);
    }

    /** What has been learned, as text to store. */
    public String exportLearned() {
        return take(call(exportLearned, engine));
    }

    /** Replace what has been learned. */
    public void importLearned(String data) {
        call(importLearned, engine, data);
    }

    @Override
    public void close() {
        call(free, engine);
        arena.close();
    }

    private MethodHandle function(String name, MemoryLayout result, MemoryLayout... arguments) {
        var type = result == null ? FunctionDescriptor.ofVoid(arguments) : FunctionDescriptor.of(result, arguments);
        return Linker.nativeLinker().downcallHandle(library.findOrThrow(name), type);
    }

    /** Calls with strings as C strings that live as long as the call. */
    private static Object call(MethodHandle function, Object... arguments) {
        try (var strings = Arena.ofConfined()) {
            for (int i = 0; i < arguments.length; i++) {
                if (arguments[i] instanceof String s) arguments[i] = strings.allocateFrom(s);
            }
            return function.invokeWithArguments(arguments);
        } catch (RuntimeException | Error e) {
            throw e;
        } catch (Throwable e) {
            throw new IllegalStateException(e);
        }
    }

    private String take(Object pointer) {
        var string = (MemorySegment) pointer;
        try {
            return string.reinterpret(Long.MAX_VALUE).getString(0);
        } finally {
            call(stringFree, string);
        }
    }

    public static void main(String[] args) {
        var out = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        try (var bangla = new Bangla(Path.of(args[0]))) {
            out.println(bangla.convert("ajke khub gorom poreche."));
            out.println(bangla.suggest("আমি তোমাকে ", "bhalobashi", 3).stream()
                    .map(Suggestion::word).collect(Collectors.joining(", ")));
            out.println(String.join(", ", bangla.predict("আমি তোমাকে ", 3)));

            // The user prefers another spelling. Keep exportLearned() for the next time.
            bangla.learn("", "bhalobashi", "ভালবাসি");
            bangla.importLearned(bangla.exportLearned());
            out.println(bangla.suggest("", "bhalobashi", 1).getFirst().word());
        }
    }
}
