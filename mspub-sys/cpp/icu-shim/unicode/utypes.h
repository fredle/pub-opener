/* A tiny stand-in for the part of ICU that libmspub uses.
 *
 * libmspub calls ICU for three things: converting 8-bit and UTF-16 text in a
 * named code page to Unicode (ucnv), guessing the code page of text from old
 * Publisher versions (ucsdet), and turning a Windows LCID into language and
 * country codes (uloc). Windows already does all three, so instead of
 * vendoring ICU (tens of megabytes of data) these headers declare the few ICU
 * functions libmspub calls, and icu_shim.cpp implements them over the Win32
 * API (MultiByteToWideChar, LCIDToLocaleName). Names and signatures follow
 * ICU's so libmspub's sources compile unchanged.
 */
#ifndef PUB_OPENER_ICU_SHIM_UTYPES_H
#define PUB_OPENER_ICU_SHIM_UTYPES_H

#include <stdint.h>

typedef int UBool;
typedef uint16_t UChar;
typedef int32_t UChar32;

typedef enum UErrorCode
{
  U_USING_DEFAULT_WARNING = -127,
  U_ZERO_ERROR = 0,
  U_ILLEGAL_ARGUMENT_ERROR = 1,
  U_MISSING_RESOURCE_ERROR = 2,
  U_INVALID_FORMAT_ERROR = 3,
  U_FILE_ACCESS_ERROR = 4,
  U_INTERNAL_PROGRAM_ERROR = 5,
  U_MEMORY_ALLOCATION_ERROR = 7,
  U_INDEX_OUTOFBOUNDS_ERROR = 8,
  U_INVALID_CHAR_FOUND = 10,
  U_TRUNCATED_CHAR_FOUND = 11,
  U_ILLEGAL_CHAR_FOUND = 12,
  U_BUFFER_OVERFLOW_ERROR = 15,
  U_UNSUPPORTED_ERROR = 16
} UErrorCode;

#define U_SUCCESS(x) ((x) <= U_ZERO_ERROR)
#define U_FAILURE(x) ((x) > U_ZERO_ERROR)

#endif
