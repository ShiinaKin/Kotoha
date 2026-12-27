#ifndef KOTOHA_H
#define KOTOHA_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* All strings are NUL-terminated UTF-8. Buffer capacities include the NUL.
 * Keys are Windows VK codes, or 0x100 + a Mac-only key code (0..127).
 * Modifiers: Alt/Option=1, Ctrl=2, Shift=4, Win/Command=8. */
enum { KH_OK = 0, KH_INVALID = 1, KH_BUFFER_TOO_SMALL = 2 };

/* Formats an enabled shortcut, e.g. Ctrl+Shift+E. A 64-byte buffer suffices.
 * On failure, a provided nonempty buffer is cleared. */
int32_t kh_format(uint32_t key, uint32_t modifiers, char *output, size_t capacity);

/* Validates the whole configuration before invoking visit synchronously, once
 * per enabled shortcut, in file order. The source ID is borrowed only during
 * the call. A NULL visitor requests validation only. The optional error buffer
 * receives an empty string on success or a localized diagnostic on failure.
 * Pass "zh-Hans", "en", or "ja" for lang (NULL defaults to "zh-Hans").
 * The input and output buffers must not overlap. */
int32_t kh_parse_in(const char *config, const char *lang, void *context,
                    void (*visit)(void *, const char *, uint32_t, uint32_t),
                    char *error, size_t capacity);

int32_t kh_parse(const char *config, void *context,
                 void (*visit)(void *, const char *, uint32_t, uint32_t),
                 char *error, size_t capacity);

#ifdef __cplusplus
}
#endif
#endif
