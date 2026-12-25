// Bangla for Go, through the C library and cgo.
//
// export CGO_CFLAGS=-I<library>/include
// export CGO_LDFLAGS="-L<library>/linux-x64 -Wl,-rpath,<library>/linux-x64"
// go run example.go
package main

/*
#cgo LDFLAGS: -lbangla
#include <stdlib.h>
#include "bangla.h"
*/
import "C"

import (
	"errors"
	"fmt"
	"strings"
	"unsafe"
)

// Bangla is an engine. It may be used by several goroutines at once.
type Bangla struct{ engine *C.BanglaEngine }

// Suggestion is a candidate for a word. Its Kind is 'm' for a match, 'c' for a
// longer word, 'l' for the exact spelling of the fixed scheme.
type Suggestion struct {
	Kind byte
	Word string
}

func New() (*Bangla, error) {
	engine := C.bangla_new()
	if engine == nil {
		return nil, errors.New("the Bangla engine did not start")
	}
	return &Bangla{engine}, nil
}

func (b *Bangla) Close() {
	C.bangla_free(b.engine)
	b.engine = nil
}

// Convert turns whole text into Bangla, taking the best word every time.
func (b *Bangla) Convert(text string) string {
	t := C.CString(text)
	defer C.free(unsafe.Pointer(t))
	return take(C.bangla_convert(b.engine, t))
}

// Suggest returns candidates for one roman word, best first.
func (b *Bangla) Suggest(before, typed string, most int) []Suggestion {
	l, t := C.CString(before), C.CString(typed)
	defer C.free(unsafe.Pointer(l))
	defer C.free(unsafe.Pointer(t))
	var out []Suggestion
	for _, line := range lines(C.bangla_suggest(b.engine, l, t, C.size_t(most))) {
		out = append(out, Suggestion{line[0], line[1:]})
	}
	return out
}

// Predict returns likely next words.
func (b *Bangla) Predict(before string, most int) []string {
	l := C.CString(before)
	defer C.free(unsafe.Pointer(l))
	return lines(C.bangla_predict(b.engine, l, C.size_t(most)))
}

// Learn remembers that word was chosen for typed after before.
func (b *Bangla) Learn(before, typed, word string) {
	l, t, w := C.CString(before), C.CString(typed), C.CString(word)
	defer C.free(unsafe.Pointer(l))
	defer C.free(unsafe.Pointer(t))
	defer C.free(unsafe.Pointer(w))
	C.bangla_learn(b.engine, l, t, w)
}

// ExportLearned returns what has been learned, as text to store.
func (b *Bangla) ExportLearned() string {
	return take(C.bangla_export_learned(b.engine))
}

// ImportLearned replaces what has been learned.
func (b *Bangla) ImportLearned(data string) {
	d := C.CString(data)
	defer C.free(unsafe.Pointer(d))
	C.bangla_import_learned(b.engine, d)
}

func take(s *C.char) string {
	defer C.bangla_string_free(s)
	return C.GoString(s)
}

func lines(s *C.char) []string {
	return strings.FieldsFunc(take(s), func(r rune) bool { return r == '\n' })
}

func main() {
	bangla, err := New()
	if err != nil {
		panic(err)
	}
	defer bangla.Close()

	fmt.Println(bangla.Convert("ajke khub gorom poreche."))
	var words []string
	for _, s := range bangla.Suggest("আমি তোমাকে ", "bhalobashi", 3) {
		words = append(words, s.Word)
	}
	fmt.Println(strings.Join(words, ", "))
	fmt.Println(strings.Join(bangla.Predict("আমি তোমাকে ", 3), ", "))

	// The user prefers another spelling. Keep ExportLearned() for the next time.
	bangla.Learn("", "bhalobashi", "ভালবাসি")
	bangla.ImportLearned(bangla.ExportLearned())
	fmt.Println(bangla.Suggest("", "bhalobashi", 1)[0].Word)
}
