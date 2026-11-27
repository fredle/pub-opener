/* Code page conversion: the ucnv calls libmspub makes. See utypes.h. */
#ifndef PUB_OPENER_ICU_SHIM_UCNV_H
#define PUB_OPENER_ICU_SHIM_UCNV_H

#include "utypes.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UConverter UConverter;

UConverter *ucnv_open(const char *converterName, UErrorCode *err);
void ucnv_close(UConverter *converter);
/* Decodes one character from [*source, sourceLimit) and advances *source
 * past it. A byte sequence that does not decode gives U+FFFD. */
UChar32 ucnv_getNextUChar(UConverter *converter, const char **source,
                          const char *sourceLimit, UErrorCode *err);

#ifdef __cplusplus
}
#endif

#endif
