#ifndef LOOM_SPELLING_H
#define LOOM_SPELLING_H

#include "loom_bridge.h"

#define LOOM_SPELLING_CHECKED 0u
#define LOOM_SPELLING_FAILED 1u
#define LOOM_SPELLING_CHANGED 2u

typedef struct { size_t start; size_t end; bool ok; bool starts_sentence; } LoomSpellingRange;

LoomBridgeAnswer loom_spelling_words(const uint16_t *_Nonnull text, size_t length);
LoomSpellingRange loom_spelling_finished(const uint16_t *_Nonnull text, size_t length);
uint8_t loom_spelling_script(const uint8_t *_Nonnull tag, size_t length);
bool loom_spelling_may_change(const uint16_t *_Nonnull word, size_t length, bool starts_sentence);
LoomBridgeAnswer loom_spelling_choice(const uint8_t *_Nonnull words, size_t length);
LoomBridgeAnswer loom_spelling_merged(const uint8_t *_Nonnull lists, size_t length, size_t limit);
LoomBridgeAnswer loom_spelling_open(const uint8_t *_Nonnull affixes, size_t affixes_length, const uint8_t *_Nonnull words, size_t words_length);

LoomBridgeAnswer loom_speller_open(const uint8_t *_Nonnull learned, size_t length, bool has_system);
bool loom_speller_load(uint64_t speller, uint8_t script, const uint64_t *_Nonnull dictionaries, size_t count);
LoomBridgeAnswer loom_speller_check(uint64_t speller, const uint16_t *_Nonnull text, size_t length, size_t start, size_t end, ptrdiff_t caret, bool in_turns);
LoomBridgeAnswer loom_speller_asked(uint64_t speller);
bool loom_speller_take(uint64_t speller, uint32_t news, const uint8_t *_Nonnull words, size_t length);
bool loom_speller_ignore(uint64_t speller, const uint16_t *_Nonnull word, size_t length);
LoomBridgeAnswer loom_speller_learn(uint64_t speller, const uint16_t *_Nonnull word, size_t length);
LoomBridgeAnswer loom_speller_system_word(uint64_t speller, const uint16_t *_Nonnull word, size_t length);
LoomBridgeAnswer loom_speller_search(uint64_t speller, const uint16_t *_Nonnull word, size_t length);
LoomBridgeAnswer loom_speller_found(uint64_t search, size_t dictionary, size_t limit);

#endif
